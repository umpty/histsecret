//! The command line: arguments in, output and exit code out.

use std::collections::BTreeSet;
use std::fmt::Display;
use std::fs;
use std::io::{self, BufWriter, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use clap::{Args, CommandFactory, Parser, Subcommand, ValueEnum};
use jiff::tz::TimeZone;
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};

use crate::detect;
use crate::edit::{self, Way};
use crate::guard;
use crate::history::{self, History, Suspect};
use crate::open;
use crate::problem::{Note, Problem};
use crate::program::Program;
use crate::report;
use crate::save::{self, Refusal};
use crate::source::{self, Environment, Source};

const FOUND: u8 = 1;
const WRONG_USAGE: u8 = 2;
const UNFINISHED: u8 = 3;
const GITLEAKS_LICENSE: &str = include_str!("../docs/licenses/gitleaks.txt");

const HELP: &str = "\
Example:
  histsecret find
  histsecret remove --dry-run
  histsecret remove

Exit codes:
  0    find and check: nothing that is certainly a secret was found
       remove: everything that was to be removed is gone
  1    find and check: a secret was found
       remove: something was not removed, or can come back
  2    wrong usage
  3    something could not be read, also when secrets were found
  129  stopped by a hangup
  130  stopped by Ctrl-C
  143  stopped by a termination signal";

const REMOVE_HELP: &str = "\
Removes every command with a secret from the histories that find reads, after
asking. What is only possibly a secret stays, unless --possible is given. With
--mask the command stays and REDACTED takes the place of the secret.

No copy of the old history is kept, because it would have the secrets. Every
other command stays as it is, with its date. The new version replaces the old
one in one step, under the locks that the shells use, and what a shell appends at
that moment is added to it. A link stays a link.

A removed secret is not safe again. It can still be in backups, snapshots,
synchronized copies, the memory of open programs and the unused space of the
disk, and others can have read it. Replace it, then remove it.

Programs that are open are named, with what makes them forget. python, node,
redis-cli, psql, mysql, mariadb, sqlite and less write their whole history back
from memory, so close them first.

With --json every line is one command as in find, with one more field:
  action    removed or masked, with --dry-run would_remove or would_mask

Examples:
  histsecret remove --dry-run
  histsecret remove --mask --yes ~/old/.zsh_history";

const CHECK_HELP: &str = "\
Reads one command from the standard input and says whether it has a secret in it.
The secret is not shown. histsecret guard uses this for every command.

Example:
  pbpaste | histsecret check";

const GUARD_HELP: &str = "\
Prints a function for the settings of the shell that keeps commands with a
certain secret out of the history file. Put this line at the end of them:

  zsh         eval \"$(histsecret guard zsh)\"        in ~/.zshrc
  bash        eval \"$(histsecret guard bash)\"       in ~/.bashrc
  fish        histsecret guard fish | source         in ~/.config/fish/config.fish
  powershell  histsecret guard powershell | Out-String | Invoke-Expression
                                                     in $PROFILE

In zsh, fish and PowerShell the command can still be called back in the same
session. bash forgets it when it has ended, so a bash that is closed while the
command runs saves it. fish can do this from version 4.0.";

const FIND_HELP: &str = "\
Without a file it reads the histories of this user: bash, zsh, fish,
PowerShell, ash, psql, mysql, mariadb, sqlite, redis-cli, valkey-cli, python,
node and less, where they are by default, where the environment says and where
HISTFILE in the settings of the shell says. Copies next to them count too, such
as .bash_history.old.

The secrets are never shown, not even a part of one. What is possibly a secret
is listed apart and does not change the exit code.

With --json every line is one command:
  file      path of the history. file_hex is added when it is not UTF-8
  program   the program it is the history of
  line      number of the line with the first secret
  time      when it was entered, or null when the history does not say
  certain   false when it is only possibly a secret
  command   the line with the secret, masked
  secrets   for each: kind, title, certain and replace, the place where a new
            one is made

Examples:
  histsecret find
  histsecret find --json ~/old/.zsh_history";

/// Finds passwords, tokens and keys in the history of shells and other programs, removes them safely and keeps new ones out
#[derive(Debug, Parser)]
#[command(name = "histsecret", version, after_help = HELP)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// List the commands with a secret in them
    #[command(after_help = FIND_HELP)]
    Find(Find),
    /// Remove the commands with a secret in them, or only the secrets
    #[command(after_help = REMOVE_HELP)]
    Remove(Remove),
    /// Say whether the command on the standard input has a secret in it
    #[command(after_help = CHECK_HELP)]
    Check(Check),
    /// Print the settings that keep secrets out of the history of a shell
    #[command(after_help = GUARD_HELP)]
    Guard { shell: guard::Shell },
    /// Print the completion script for a shell
    Completions { shell: clap_complete::Shell },
    /// Print the manual page of the program or of one command
    Man { command: Option<Page> },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Page {
    Find,
    Remove,
    Check,
    Guard,
}

#[derive(Debug, Args)]
struct Find {
    #[command(flatten)]
    selection: Selection,
}

#[derive(Debug, Args)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each is an option of the command line"
)]
struct Remove {
    #[command(flatten)]
    selection: Selection,
    /// Also remove what is only possibly a secret
    #[arg(long)]
    possible: bool,
    /// Keep the command and write REDACTED instead of the secret
    #[arg(long)]
    mask: bool,
    /// Show what would be removed and change nothing
    #[arg(long)]
    dry_run: bool,
    /// Remove without asking
    #[arg(long, short)]
    yes: bool,
}

#[derive(Debug, Args)]
struct Check {
    /// The program that the command is for
    #[arg(long, value_enum, default_value = "bash")]
    program: Program,
    /// Say nothing
    #[arg(long, short)]
    quiet: bool,
}

#[derive(Debug, Args)]
struct Selection {
    /// Histories to read instead of those of this user. - is the standard input
    #[arg(value_name = "FILE")]
    files: Vec<PathBuf>,
    /// The program that wrote the files, when their names do not say so
    #[arg(long, value_enum, requires = "files")]
    program: Option<Program>,
    /// Print one JSON object for each command
    #[arg(long)]
    json: bool,
    /// Leave out what is only possibly a secret, and the summary
    #[arg(long, short)]
    quiet: bool,
}

enum Failure {
    Problem(Problem),
    Output(io::Error),
}

impl From<io::Error> for Failure {
    fn from(error: io::Error) -> Self {
        Self::Output(error)
    }
}

impl From<Problem> for Failure {
    fn from(problem: Problem) -> Self {
        Self::Problem(problem)
    }
}

/// Runs the program with the arguments of the process.
pub fn main() -> ExitCode {
    keep_content_out_of_panics();
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(error) => return explain(&error),
    };
    let result = match cli.command {
        Command::Find(find) => run_find(&find),
        Command::Remove(remove) => run_remove(&remove),
        Command::Check(check) => run_check(&check),
        Command::Guard { shell } => print(shell.settings().as_bytes()),
        Command::Completions { shell } => print(&completions(shell)),
        Command::Man { command } => manual(command).and_then(|page| print(&page)),
    };
    match result {
        Ok(code) => ExitCode::from(code),
        Err(Failure::Problem(problem)) => {
            complain(&problem);
            ExitCode::from(UNFINISHED)
        }
        Err(Failure::Output(error)) if error.kind() == io::ErrorKind::BrokenPipe => {
            ExitCode::SUCCESS
        }
        Err(Failure::Output(error)) => {
            complain(&format!("cannot write the output: {error}"));
            ExitCode::from(UNFINISHED)
        }
    }
}

/// A message of a panic can quote the data that caused it, so only the place is
/// shown.
fn keep_content_out_of_panics() {
    std::panic::set_hook(Box::new(|panic| {
        let place = panic
            .location()
            .map_or_else(String::new, |place| format!(" at {place}"));
        complain(&format!("stopped by a fault in the program{place}"));
    }));
}

/// Prints help and version to stdout, and wrong usage to stderr with the usage
/// line, which the parser leaves out for some errors.
fn explain(error: &clap::Error) -> ExitCode {
    let message = error.to_string();
    if !error.use_stderr() {
        return match io::stdout().write_all(message.as_bytes()) {
            Err(error) if error.kind() != io::ErrorKind::BrokenPipe => ExitCode::from(UNFINISHED),
            _ => ExitCode::SUCCESS,
        };
    }
    let mut stderr = io::stderr();
    let _ = stderr.write_all(message.as_bytes());
    if !message.contains("Usage: ") {
        let _ = writeln!(stderr, "\n{}", usage());
    }
    ExitCode::from(WRONG_USAGE)
}

/// The usage line of the command that was given, or of the program.
fn usage() -> clap::builder::StyledStr {
    let mut program = Cli::command();
    program.build();
    let name = std::env::args_os().nth(1).unwrap_or_default();
    match program.find_subcommand_mut(name) {
        Some(command) => command.render_usage(),
        None => program.render_usage(),
    }
}

/// Writes a message to stderr. There is nowhere to report a failure to do so.
fn complain(message: &impl Display) {
    let _ = writeln!(io::stderr(), "histsecret: {message}");
}

fn print(content: &[u8]) -> Result<u8, Failure> {
    io::stdout().write_all(content)?;
    Ok(0)
}

fn completions(shell: clap_complete::Shell) -> Vec<u8> {
    let mut script = Vec::new();
    clap_complete::generate(shell, &mut Cli::command(), "histsecret", &mut script);
    script
}

fn manual(page: Option<Page>) -> Result<Vec<u8>, Failure> {
    let mut program = Cli::command().disable_help_subcommand(true);
    program.build();
    let name = page.map(|page| match page {
        Page::Find => "find",
        Page::Remove => "remove",
        Page::Check => "check",
        Page::Guard => "guard",
    });
    let command = match name.and_then(|name| program.find_subcommand(name)) {
        Some(command) => command.clone(),
        None => program,
    };
    let mut page = Vec::new();
    clap_mangen::Man::new(command).render(&mut page)?;
    if name.is_none() {
        writeln!(
            page,
            ".SH LICENSES\nThe forms of the tokens come from gitleaks:\n.PP\n.nf"
        )?;
        writeln!(page, "{}.fi", GITLEAKS_LICENSE.replace('\\', "\\e"))?;
    }
    Ok(page)
}

/// The histories that were read, and whether that worked for all of them.
struct Loaded {
    histories: Vec<History>,
    is_complete: bool,
    /// The real paths of those that a program can be writing now.
    live: BTreeSet<PathBuf>,
}

impl Loaded {
    fn code(&self, is_done: bool) -> u8 {
        match (is_done, self.is_complete) {
            (_, false) => UNFINISHED,
            (true, true) => 0,
            (false, true) => FOUND,
        }
    }
}

fn load(selection: &Selection) -> Result<Loaded, Failure> {
    let environment = Environment::new(|name| std::env::var_os(name));
    let mut notes = Vec::new();
    let mut live;
    let results: Vec<_> = if selection.files.is_empty() {
        let sources = source::sources(&environment?);
        notes = sources.notes;
        live = sources.found;
        live.iter()
            .map(|source| named(&source.path, Some(source.program)))
            .collect()
    } else {
        live = environment.map_or_else(
            |_| Vec::new(),
            |environment| source::sources(&environment).found,
        );
        let wanted: BTreeSet<PathBuf> = selection
            .files
            .iter()
            .filter_map(|path| fs::canonicalize(path).ok())
            .collect();
        live.retain(|source| {
            fs::canonicalize(&source.path).is_ok_and(|path| wanted.contains(&path))
        });
        let files = selection.files.iter();
        files.map(|path| named(path, selection.program)).collect()
    };
    live.retain(|source| !source.is_copy);
    notes.extend(unsaved(&live, &open::open_programs()));
    notes.iter().for_each(complain);
    let mut loaded = Loaded {
        histories: Vec::new(),
        is_complete: true,
        live: live
            .iter()
            .filter_map(|source| fs::canonicalize(&source.path).ok())
            .collect(),
    };
    for result in results {
        match result {
            Ok(history) => loaded.histories.push(history),
            Err(problem) => {
                complain(&problem);
                loaded.is_complete = false;
            }
        }
    }
    Ok(loaded)
}

/// A file that was given on the command line.
fn named(path: &Path, program: Option<Program>) -> Result<History, Problem> {
    let (path, content) = if path.as_os_str() == "-" {
        let path = PathBuf::from("standard input");
        let mut content = Vec::new();
        io::stdin()
            .take(history::LARGEST + 1)
            .read_to_end(&mut content)
            .map_err(|source| Problem::Read {
                path: path.clone(),
                source,
            })?;
        if content.len() as u64 > history::LARGEST {
            return Err(Problem::TooLarge(path));
        }
        (path, content)
    } else {
        (path.to_owned(), history::read(path)?)
    };
    if source::is_packed(&path, &content) {
        return Err(Problem::Packed(path));
    }
    let program = program
        .or_else(|| source::guess(&path, &content))
        .ok_or_else(|| Problem::UnknownProgram(path.clone()))?;
    Ok(History::new(path, program, content))
}

/// Programs that write their history when they close.
fn unsaved(sources: &[Source], open: &[Program]) -> Vec<Note> {
    [
        Program::Bash,
        Program::Zsh,
        Program::Python,
        Program::Psql,
        Program::Mysql,
        Program::Mariadb,
        Program::Sqlite,
        Program::Less,
    ]
    .into_iter()
    .filter(|program| sources.iter().any(|source| source.program == *program))
    .filter_map(|program| {
        let count = open.iter().filter(|open| **open == program).count();
        (count > 0).then_some(Note::Unsaved { program, count })
    })
    .collect()
}

fn run_find(find: &Find) -> Result<u8, Failure> {
    let selection = &find.selection;
    let loaded = load(selection)?;
    let suspects = history::suspects(&loaded.histories);
    let mut list = List::new(selection.json, None);
    for is_certain in [true, false] {
        if is_certain || !selection.quiet {
            let of = |suspect: &&Suspect| suspect.is_certain() == is_certain;
            let heading = if is_certain {
                ""
            } else {
                "Possibly a secret:\n"
            };
            list.add(&loaded.histories, &suspects, heading, of)?;
        }
    }
    let counts = list.counts;
    list.finish()?;
    for (history, suspects) in loaded.histories.iter().zip(&suspects) {
        if suspects.iter().any(Suspect::is_certain) && history::is_readable_by_others(&history.path)
        {
            complain(&Note::Readable(history.path.clone()));
        }
    }
    if !selection.quiet {
        complain(&format!(
            "{} with a secret and {} with possibly one, in {}",
            count(counts[0], "command", "commands"),
            counts[1],
            count(loaded.histories.len(), "history", "histories"),
        ));
    }
    Ok(loaded.code(counts[0] == 0))
}

/// The commands on the standard output, and below them where new secrets are
/// made.
struct List<'a> {
    out: BufWriter<io::StdoutLock<'static>>,
    is_json: bool,
    action: Option<&'static str>,
    shown: Vec<&'a Suspect>,
    /// How many are certain, and how many are not.
    counts: [usize; 2],
}

impl<'a> List<'a> {
    fn new(is_json: bool, action: Option<&'static str>) -> Self {
        let out = BufWriter::new(io::stdout().lock());
        Self {
            out,
            is_json,
            action,
            shown: Vec::new(),
            counts: [0, 0],
        }
    }

    fn add(
        &mut self,
        histories: &[History],
        suspects: &'a [Vec<Suspect>],
        mut heading: &str,
        of: impl Fn(&&'a Suspect) -> bool,
    ) -> io::Result<()> {
        for (history, suspects) in histories.iter().zip(suspects) {
            let part: Vec<&Suspect> = suspects.iter().filter(&of).collect();
            if part.is_empty() {
                continue;
            }
            if self.is_json {
                report::json(&mut self.out, history, &part, self.action)?;
            } else {
                let gap = if self.shown.is_empty() { "" } else { "\n" };
                write!(self.out, "{gap}{heading}")?;
                report::text(&mut self.out, history, &part, &TimeZone::system())?;
                heading = "";
            }
            for suspect in &part {
                self.counts[usize::from(!suspect.is_certain())] += 1;
            }
            self.shown.extend(part);
        }
        Ok(())
    }

    fn finish(mut self) -> io::Result<()> {
        if !(self.is_json || self.shown.is_empty()) {
            writeln!(
                self.out,
                "\nReplace these, because removing one does not make it safe again:"
            )?;
            report::replacements(&mut self.out, &self.shown)?;
        }
        self.out.flush()
    }
}

fn run_check(check: &Check) -> Result<u8, Failure> {
    let path = PathBuf::from("standard input");
    let mut text = Vec::new();
    io::stdin()
        .take(history::LARGEST + 1)
        .read_to_end(&mut text)
        .map_err(|source| Problem::Read {
            path: path.clone(),
            source,
        })?;
    if text.len() as u64 > history::LARGEST {
        return Err(Problem::TooLarge(path).into());
    }
    let secrets = detect::secrets(&text, check.program.language());
    let mut titles: Vec<&str> = secrets
        .iter()
        .filter(|secret| secret.is_certain)
        .map(|secret| secret.kind.title)
        .collect();
    titles.dedup();
    if titles.is_empty() {
        return Ok(0);
    }
    if !check.quiet {
        complain(&format!("secret in this command: {}", titles.join(", ")));
    }
    Ok(FOUND)
}

fn run_remove(remove: &Remove) -> Result<u8, Failure> {
    let selection = &remove.selection;
    if selection.files.iter().any(|file| file.as_os_str() == "-") {
        complain(&Problem::StandardInput);
        return Ok(WRONG_USAGE);
    }
    let may_ask = io::stdin().is_terminal() && io::stderr().is_terminal();
    if !(remove.dry_run || remove.yes || may_ask) {
        complain(&"nobody to ask. Add --yes to remove, or --dry-run to see what would be removed");
        return Ok(WRONG_USAGE);
    }
    let loaded = load(selection)?;
    let mut suspects = history::suspects(&loaded.histories);
    for suspects in &mut suspects {
        suspects.retain(|suspect| remove.possible || suspect.is_certain());
    }
    let total = suspects.iter().map(Vec::len).sum();
    if remove.dry_run || !(selection.json || remove.yes) {
        let mut list = List::new(selection.json, Some(remove.action().would));
        list.add(&loaded.histories, &suspects, "", |_| true)?;
        list.finish()?;
    }
    let refused = refusals(&loaded.histories, &suspects);
    refused.iter().flatten().for_each(complain);
    let is_complete = refused.iter().all(Option::is_none);
    if remove.dry_run || total == 0 {
        if !remove.dry_run {
            clean_up(&loaded.histories, &Stop::listen()?);
        }
        if !selection.quiet {
            let nothing = ["nothing was changed", "nothing to remove"];
            complain(&nothing[usize::from(total == 0)]);
        }
        return Ok(loaded.code(is_complete));
    }
    if !remove.yes && !confirm(total, remove.mask)? {
        complain(&"nothing was changed");
        return Ok(FOUND);
    }
    let stop = Stop::listen()?;
    clean_up(&loaded.histories, &stop);
    let removed = carry_out(remove, &loaded.histories, &suspects, &refused, &stop)?;
    if let Some(code) = stop.code() {
        complain(&"stopped");
        return Ok(code);
    }
    let comes_back = tell_what_remains(&removed.histories, &loaded.live, selection.quiet);
    Ok(loaded.code(is_complete && removed.is_complete && !comes_back))
}

/// The words for what is done with a command, in JSON and for people.
struct Action {
    would: &'static str,
    done: &'static str,
    way: Way,
}

impl Remove {
    fn action(&self) -> Action {
        if self.mask {
            Action {
                would: "would_mask",
                done: "masked",
                way: Way::Mask,
            }
        } else {
            Action {
                would: "would_remove",
                done: "removed",
                way: Way::Remove,
            }
        }
    }
}

struct Removed<'a> {
    histories: Vec<&'a History>,
    is_complete: bool,
}

/// Changes every history that has a suspect and was not refused.
fn carry_out<'a>(
    remove: &Remove,
    histories: &'a [History],
    suspects: &'a [Vec<Suspect>],
    refused: &[Option<Problem>],
    stop: &Stop,
) -> Result<Removed<'a>, Failure> {
    let selection = &remove.selection;
    let action = remove.action();
    let mut list = List::new(selection.json, Some(action.done));
    let mut removed = Removed {
        histories: Vec::new(),
        is_complete: true,
    };
    let mut commands = 0;
    for (at, history) in histories.iter().enumerate() {
        if suspects[at].is_empty() || refused[at].is_some() {
            continue;
        }
        if stop.code().is_some() {
            break;
        }
        if let Err(problem) = change(history, &suspects[at], action.way, &stop.flag) {
            complain(&problem);
            removed.is_complete = false;
            continue;
        }
        commands += suspects[at].len();
        removed.histories.push(history);
        if selection.json || (remove.yes && !selection.quiet) {
            list.add(&histories[at..=at], &suspects[at..=at], "", |_| true)?;
        }
    }
    list.finish()?;
    if !selection.quiet {
        complain(&format!(
            "{} {} in {}",
            action.done,
            count(commands, "command", "commands"),
            count(removed.histories.len(), "history", "histories"),
        ));
    }
    Ok(removed)
}

/// Problems that are known before anything is changed, so that a dry run says
/// them too.
fn refusals(histories: &[History], suspects: &[Vec<Suspect>]) -> Vec<Option<Problem>> {
    let refusal = |(history, suspects): (&History, &Vec<Suspect>)| {
        let source = save::examine(&history.path)
            .err()
            .filter(|_| !suspects.is_empty())?;
        Some(Problem::Change {
            path: history.path.clone(),
            source,
        })
    };
    histories.iter().zip(suspects).map(refusal).collect()
}

fn clean_up(histories: &[History], stop: &Stop) {
    for history in histories {
        if let Err(source) = save::clean_up(&history.path, history.program, &stop.flag) {
            complain(&Problem::Change {
                path: history.path.clone(),
                source,
            });
        }
    }
}

/// Takes the suspects out of the history as it is now, which can have more
/// commands than when it was read.
fn change(
    history: &History,
    suspects: &[Suspect],
    way: Way,
    stop: &AtomicBool,
) -> Result<(), Problem> {
    let path = &history.path;
    let chosen: BTreeSet<&[u8]> = suspects
        .iter()
        .map(|suspect| suspect.text.bytes.as_slice())
        .collect();
    let chosen_in = |content: &[u8]| {
        let now = History::new(path.clone(), history.program, content.to_vec());
        let found = history::among(&now, suspects, &chosen);
        (now, found)
    };
    let mut edit = |content: &[u8]| {
        let (now, found) = chosen_in(content);
        if found.is_empty() {
            return Ok(None);
        }
        let found: Vec<&Suspect> = found.iter().collect();
        edit::without(&now, &found, way)
            .map(Some)
            .map_err(|_| Refusal::WouldDamage)
    };
    save::save(path, history.program, stop, &mut edit).map_err(|source| Problem::Change {
        path: path.clone(),
        source,
    })?;
    let (_, left) = chosen_in(&history::read(path)?);
    if left.is_empty() {
        Ok(())
    } else {
        Err(Problem::CameBack(path.clone()))
    }
}

/// Says where the secrets can still be. Returns whether an open program is going
/// to write them back.
fn tell_what_remains(changed: &[&History], live: &BTreeSet<PathBuf>, is_quiet: bool) -> bool {
    let open = open::open_programs();
    let is_live = |history: &&&History| {
        fs::canonicalize(&history.path).is_ok_and(|path| live.contains(&path))
    };
    let mut programs: Vec<Program> = changed
        .iter()
        .filter(is_live)
        .map(|history| history.program)
        .collect();
    programs.sort();
    programs.dedup();
    let mut comes_back = false;
    for program in programs {
        let count = open.iter().filter(|open| **open == program).count();
        if count > 0 && (program.writes_all_back() || !is_quiet) {
            complain(&Note::Remembers { program, count });
            comes_back |= program.writes_all_back();
        }
    }
    if !is_quiet {
        for history in changed {
            if save::is_in_repository(&history.path) {
                complain(&Note::Repository(history.path.clone()));
            }
        }
    }
    comes_back
}

fn confirm(total: usize, is_mask: bool) -> io::Result<bool> {
    let question = if is_mask {
        format!(
            "Mask the secrets in {}? [y/N] ",
            count(total, "command", "commands")
        )
    } else {
        format!("Remove {}? [y/N] ", count(total, "command", "commands"))
    };
    write!(io::stderr(), "{question}")?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    Ok(["y", "yes"].contains(&answer.trim().to_ascii_lowercase().as_str()))
}

/// Signals that ask the program to stop, which it does between two files.
struct Stop {
    flag: Arc<AtomicBool>,
    signal: Arc<AtomicUsize>,
}

impl Stop {
    fn listen() -> io::Result<Self> {
        let stop = Self {
            flag: Arc::default(),
            signal: Arc::default(),
        };
        for (signal, code) in [(SIGHUP, 129), (SIGINT, 130), (SIGTERM, 143)] {
            signal_hook::flag::register_usize(signal, Arc::clone(&stop.signal), code)?;
            signal_hook::flag::register(signal, Arc::clone(&stop.flag))?;
        }
        Ok(stop)
    }

    fn code(&self) -> Option<u8> {
        let code = self.signal.load(Ordering::Relaxed);
        u8::try_from(code).ok().filter(|code| *code != 0)
    }
}

fn count(number: usize, one: &str, many: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { many })
}

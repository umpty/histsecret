//! The command line: arguments in, output and exit code out.

mod find;
mod help;
mod list;
mod load;
mod remove;

use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, CommandFactory, Parser, Subcommand, ValueEnum};

use self::find::{run_check, run_find};
use self::help::{CHECK_HELP, FIND_HELP, GUARD_HELP, HELP, REMOVE_HELP};
use self::list::Output;
use self::remove::run_remove;
use crate::guard;
use crate::problem::{Problem, complain};
use crate::program::Program;

const FOUND: u8 = 1;
const WRONG_USAGE: u8 = 2;
const UNFINISHED: u8 = 3;
const CAN_COME_BACK: u8 = 4;
const GITLEAKS_LICENSE: &str = include_str!("../docs/licenses/gitleaks.txt");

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
    /// Read what history of bash prints and print the numbers of the commands
    #[arg(long)]
    numbered: bool,
    /// Say for each number whether this history has the command already
    #[arg(long, value_name = "FILE", requires = "numbered")]
    saved_in: Option<PathBuf>,
    /// Remove the commands from that history
    #[arg(long, requires = "saved_in")]
    remove: bool,
    /// Say nothing on the standard error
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

fn print(content: &[u8]) -> Result<u8, Failure> {
    let mut out = Output(io::stdout().lock());
    out.write_all(content)?;
    out.flush()?;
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

fn count(number: usize, one: &str, many: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { many })
}

#[cfg(test)]
mod tests {
    use super::*;

    const STARTED: &str = "HISTSECRET_TEST_PANICS";

    /// Only for the process that the test below starts.
    #[test]
    fn panics_when_asked() {
        if let Some(content) = std::env::var_os(STARTED) {
            keep_content_out_of_panics();
            std::panic::panic_any(content.into_string().unwrap());
        }
    }

    #[test]
    fn a_panic_shows_nothing_of_a_history() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "--nocapture", "cli::tests::panics_when_asked"])
            .env(STARTED, "Tr0ub4dor")
            .env("RUST_BACKTRACE", "full")
            .output()
            .unwrap();
        assert!(!output.status.success());
        let shown = [output.stdout, output.stderr].concat();
        let shown = String::from_utf8_lossy(&shown);
        assert!(
            shown.contains("stopped by a fault in the program at src/cli.rs"),
            "{shown}"
        );
        assert!(!shown.contains("Tr0ub4dor"), "{shown}");
    }
}

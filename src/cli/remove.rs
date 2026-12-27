//! `remove`, the only command that changes something.

use std::collections::BTreeSet;
use std::fs;
use std::io::{self, IsTerminal, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};

use super::list::List;
use super::load::{Loaded, load};
use super::{CAN_COME_BACK, FOUND, Failure, Remove, WRONG_USAGE, complain, count};
use crate::edit::{self, Way};
use crate::history::{self, History, Suspect};
use crate::open;
use crate::problem::{Note, Problem};
use crate::program::Program;
use crate::save::{self, Refusal};
use crate::settings::Rewrites;

pub(super) fn run_remove(remove: &Remove) -> Result<u8, Failure> {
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
    let all: usize = suspects.iter().map(Vec::len).sum();
    for suspects in &mut suspects {
        suspects.retain(|suspect| remove.possible || suspect.is_certain());
    }
    let total: usize = suspects.iter().map(Vec::len).sum();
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
            tell_what_is_possible(all - total);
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
    if !selection.quiet {
        tell_what_is_possible(all - total);
    }
    let comes_back = tell_what_remains(&removed.histories, &loaded, selection.quiet);
    match loaded.code(is_complete && removed.is_complete) {
        0 if comes_back => Ok(CAN_COME_BACK),
        code => Ok(code),
    }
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
    // An output that is full is no reason to leave the rest undone.
    let mut shown = Ok(());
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
        if shown.is_ok() && (selection.json || (remove.yes && !selection.quiet)) {
            shown = list.add(&histories[at..=at], &suspects[at..=at], "", |_| true);
        }
    }
    let shown = shown.and_then(|()| list.finish());
    if !selection.quiet {
        complain(&format!(
            "{} {} in {}",
            action.done,
            count(commands, "command", "commands"),
            count(removed.histories.len(), "history", "histories"),
        ));
    }
    shown?;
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

fn tell_what_is_possible(count_left: usize) {
    if count_left > 0 {
        let commands = count(count_left, "command has", "commands have");
        complain(&format!(
            "{commands} only possibly a secret. find shows them, and --possible removes them"
        ));
    }
}

/// Says where the secrets can still be. Returns whether an open program can write
/// them back.
fn tell_what_remains(changed: &[&History], loaded: &Loaded, is_quiet: bool) -> bool {
    let open = open::open_programs();
    let is_live = |history: &&&History| {
        fs::canonicalize(&history.path).is_ok_and(|path| loaded.live.contains(&path))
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
        let rewrites = loaded.rewrites(program);
        if count > 0 && (rewrites != Rewrites::No || !is_quiet) {
            complain(&Note::Remembers {
                program,
                count,
                rewrites,
            });
            comes_back |= rewrites != Rewrites::No;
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

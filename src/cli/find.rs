//! `find` and `check`, which change nothing.

use std::fmt::Write;
use std::io::{self, Read};
use std::path::PathBuf;

use super::list::List;
use super::load::load;
use super::{Check, FOUND, Failure, Find, complain, count, print};
use crate::detect;
use crate::history::{self, Suspect};
use crate::numbered;
use crate::problem::{Note, Problem};

pub(super) fn run_find(find: &Find) -> Result<u8, Failure> {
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

pub(super) fn run_check(check: &Check) -> Result<u8, Failure> {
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
    if check.numbered {
        return check_list(check, &text);
    }
    let titles = numbered::titles(&detect::secrets(&text, check.program.language()));
    if titles.is_empty() {
        return Ok(0);
    }
    tell(check, "this command", &titles);
    Ok(FOUND)
}

/// Prints the numbers of the commands with a secret in the list of a shell.
fn check_list(check: &Check, list: &[u8]) -> Result<u8, Failure> {
    let suspects = numbered::suspects(list, check.program);
    if suspects.is_empty() {
        return Ok(0);
    }
    let saved = match &check.saved_in {
        Some(path) if path.is_file() => history::read(path)?,
        _ => Vec::new(),
    };
    let mut numbers = String::new();
    for suspect in &suspects {
        let saved = ["", " saved"][usize::from(numbered::is_saved(&saved, suspect))];
        let _ = writeln!(numbers, "{}{saved}", suspect.number);
    }
    if let Some(path) = check.saved_in.as_ref().filter(|_| check.remove) {
        numbered::take_out(path, check.program, &suspects).map_err(|source| Problem::Change {
            path: path.clone(),
            source,
        })?;
    }
    let mut titles: Vec<&str> = suspects
        .iter()
        .rev()
        .flat_map(|suspect| suspect.titles.iter().copied())
        .collect();
    titles.dedup();
    let what = ["these commands", "this command"][usize::from(suspects.len() == 1)];
    tell(check, what, &titles);
    print(numbers.as_bytes())?;
    Ok(FOUND)
}

fn tell(check: &Check, what: &str, titles: &[&str]) {
    if !check.quiet {
        complain(&format!("secret in {what}: {}", titles.join(", ")));
    }
}

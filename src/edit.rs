//! Takes commands out of the content of a history, or only their secrets.

use std::collections::HashSet;
use std::ops::Range;

use crate::detect;
use crate::format::{self, Entry, Notation, find};
use crate::history::{History, Suspect};
use crate::program::Program;

/// What stays in the place of a secret. It is written the same in every
/// history, and is not taken for a secret again.
pub const REDACTED: &[u8] = b"REDACTED";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// The whole command goes.
    Remove,
    /// Only the secret goes.
    Mask,
}

/// The new content does not hold what it should, so it must not be used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unsafe;

/// How often a masked command is searched again for what the first search did not
/// see beside the secret.
const ROUNDS: usize = 8;

/// The content of the history without the secrets of these suspects. The
/// result was read again and compared: every other command is still there, in
/// the same order and with the same date. No secret of a suspect is left, no word
/// of one, and nothing that the search takes for another.
pub fn without(history: &History, suspects: &[&Suspect], way: Way) -> Result<Vec<u8>, Unsafe> {
    if way == Way::Remove {
        let lines = removed(history, suspects).into_iter();
        let new = replaced(history, lines.map(|lines| (lines, &b""[..])).collect());
        return is_right(history, &new, suspects, way)
            .then_some(new.content)
            .ok_or(Unsafe);
    }
    let changes = |history: &History, suspects: &[&Suspect]| {
        suspects
            .iter()
            .flat_map(|suspect| masked(history, suspect))
            .collect()
    };
    let mut new = replaced(history, changes(history, suspects));
    for _ in 0..ROUNDS {
        if !is_right(history, &new, suspects, way) {
            return Err(Unsafe);
        }
        let left: Vec<Suspect> = suspects
            .iter()
            .filter_map(|suspect| new.suspect(suspect.entry))
            .collect();
        if left.is_empty() {
            return Ok(new.content);
        }
        let left: Vec<&Suspect> = left.iter().collect();
        new = replaced(&new, changes(&new, &left));
    }
    Err(Unsafe)
}

/// The history with something else in some places.
fn replaced(history: &History, mut changes: Vec<(Range<usize>, &[u8])>) -> History {
    changes.sort_by_key(|(place, _)| (place.start, place.end));
    let old = &history.content;
    let mut content = Vec::with_capacity(old.len());
    let mut at = 0;
    for (place, instead) in changes {
        if place.start < at {
            at = at.max(place.end);
            continue;
        }
        content.extend_from_slice(&old[at..place.start]);
        content.extend_from_slice(instead);
        at = place.end;
    }
    content.extend_from_slice(&old[at..]);
    let ends_with_a_command = content.ends_with(b"\n") && !content.ends_with(b"\n\n");
    if !old.ends_with(b"\n") && ends_with_a_command && content.len() > 1 {
        content.pop();
    }
    History::new(history.path.clone(), history.program, content)
}

/// The lines of the commands, and a line with a date that no command is left
/// for.
fn removed(history: &History, suspects: &[&Suspect]) -> Vec<Range<usize>> {
    let selected: HashSet<usize> = suspects.iter().map(|suspect| suspect.entry).collect();
    let is_selected = |(number, _): &(usize, &Entry)| selected.contains(number);
    let entries = || history.entries.iter().enumerate();
    let needed: HashSet<usize> = entries()
        .filter(|entry| !is_selected(entry))
        .filter_map(|(_, entry)| entry.stamp.as_ref().map(|stamp| stamp.start))
        .collect();
    let mut lines = Vec::new();
    for (_, entry) in entries().filter(is_selected) {
        lines.extend(
            entry
                .stamp
                .clone()
                .filter(|stamp| !needed.contains(&stamp.start)),
        );
        lines.push(entry.lines.clone());
    }
    lines.dedup();
    lines
}

fn masked<'a>(history: &History, suspect: &Suspect) -> Vec<(Range<usize>, &'a [u8])> {
    let entry = &history.entries[suspect.entry];
    let mut changes: Vec<(Range<usize>, &[u8])> = suspect
        .places()
        .iter()
        .map(|place| (suspect.text.in_file(place), REDACTED))
        .collect();
    if entry.notation == Notation::Fish {
        let raw: Vec<Vec<u8>> = changes
            .iter()
            .map(|(place, _)| history.content[place.clone()].to_vec())
            .collect();
        let mut start = entry.body.end;
        for line in
            history.content[entry.body.end..entry.lines.end].split_inclusive(|byte| *byte == b'\n')
        {
            if raw.iter().any(|secret| find(line, secret).is_some()) {
                changes.push((start..start + line.len(), b""));
            }
            start += line.len();
        }
    }
    changes
}

fn is_right(old: &History, new: &History, suspects: &[&Suspect], way: Way) -> bool {
    let selected: HashSet<usize> = suspects.iter().map(|suspect| suspect.entry).collect();
    let (before, after) = match way {
        Way::Remove => (lines(old, &selected), lines(new, &HashSet::new())),
        Way::Mask if old.entries.len() == new.entries.len() => {
            (lines(old, &selected), lines(new, &selected))
        }
        Way::Mask => return false,
    };
    // A line that had no date of its own gets one when it is the first that is
    // left below it.
    let is_same = |(before, after): (&Line, &Line)| {
        before.text == after.text && (before.date.is_none() || before.date == after.date)
    };
    before.len() == after.len()
        && before.iter().zip(&after).all(is_same)
        && (way == Way::Remove || suspects.iter().all(|suspect| is_masked(new, suspect)))
}

struct Line {
    text: Vec<u8>,
    date: Option<i64>,
}

/// The commands in the history without some of them. Those of bash are taken
/// line by line, because which lines belong together is a guess there.
fn lines(history: &History, without: &HashSet<usize>) -> Vec<Line> {
    let is_by_line = matches!(history.program, Program::Bash | Program::Ash);
    let mut lines = Vec::new();
    for (number, entry) in history.entries.iter().enumerate() {
        if without.contains(&number) {
            continue;
        }
        let text = format::text(&history.content, entry).bytes;
        let parts = if is_by_line { usize::MAX } else { 1 };
        for (at, part) in text.splitn(parts, |byte| *byte == b'\n').enumerate() {
            lines.push(Line {
                text: part.to_vec(),
                date: entry.time.filter(|_| at == 0),
            });
        }
    }
    lines
}

/// Whether no secret of the suspect is left, nor a word of one, neither as it was
/// typed nor as it was written in the file. One that is short or common can still
/// be in the command, where it is no secret.
fn is_masked(new: &History, suspect: &Suspect) -> bool {
    let entry = &new.entries[suspect.entry];
    let written = &new.content[entry.lines.clone()];
    let text = format::text(&new.content, entry);
    suspect.values().flat_map(detect::words_of).all(|secret| {
        find(REDACTED, secret).is_some()
            || (find(&text.bytes, secret).is_none() && find(written, secret).is_none())
    })
}

#[cfg(test)]
mod tests;

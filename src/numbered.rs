//! The list of commands that `history` of bash prints, and those of them that
//! are in the history file already.

use std::ops::Range;
use std::path::Path;
use std::sync::atomic::AtomicBool;

use crate::detect::{self, Found};
use crate::program::Program;
use crate::save::{self, Refusal};

/// A command of the list with a certain secret.
#[derive(Debug, PartialEq, Eq)]
pub struct Numbered<'a> {
    pub number: u64,
    pub text: &'a [u8],
    pub titles: Vec<&'static str>,
}

/// The commands with a certain secret, the last one first, because the numbers
/// after a deleted command change.
pub fn suspects(list: &[u8], program: Program) -> Vec<Numbered<'_>> {
    commands(list)
        .into_iter()
        .rev()
        .filter_map(|(number, place)| {
            let text = &list[place];
            let titles = titles(&detect::secrets(text, program.language()));
            (!titles.is_empty()).then_some(Numbered {
                number,
                text,
                titles,
            })
        })
        .collect()
}

pub fn titles(secrets: &[Found]) -> Vec<&'static str> {
    let mut titles: Vec<&str> = secrets
        .iter()
        .filter(|secret| secret.is_certain)
        .map(|secret| secret.kind.title)
        .collect();
    titles.dedup();
    titles
}

/// A line starts a command only when it has the number after that of the last
/// one, because a command can have lines of its own that look like a list.
fn commands(list: &[u8]) -> Vec<(u64, Range<usize>)> {
    let mut commands: Vec<(u64, Range<usize>)> = Vec::new();
    let mut at = 0;
    for line in list.split_inclusive(|byte| *byte == b'\n') {
        if let Some((number, start)) = head(line) {
            let next = commands.last().map(|last| last.0 + 1);
            if next.is_none_or(|next| next == number) {
                if let Some(last) = commands.last_mut() {
                    last.1.end = at - 1;
                }
                commands.push((number, at + start..list.len()));
            }
        }
        at += line.len();
    }
    if let Some(last) = commands.last_mut()
        && list.ends_with(b"\n")
    {
        last.1.end -= 1;
    }
    commands
}

/// The number at the start of a line of the list, and where the command starts.
/// The guard asks for a date that is only the byte 0x1f, and bash writes ??
/// where it knows no date.
fn head(line: &[u8]) -> Option<(u64, usize)> {
    let blank = line.iter().take_while(|byte| **byte == b' ').count();
    let digits = line[blank..]
        .iter()
        .take_while(|byte| byte.is_ascii_digit());
    let end = blank + digits.count();
    let number = std::str::from_utf8(&line[blank..end]).ok()?.parse().ok()?;
    let rest = &line[end..];
    if !(rest.starts_with(b"  ") || rest.starts_with(b"* ")) {
        return None;
    }
    let marks: [&[u8]; 2] = [b"\x1f", b"??"];
    let mark = marks.iter().find(|mark| rest[2..].starts_with(mark))?;
    Some((number, end + 2 + mark.len()))
}

/// Where a command was written last, with the line of its date.
fn last_saved(content: &[u8], command: &[u8]) -> Option<Range<usize>> {
    let ends = |end: usize| content.get(end).is_none_or(|byte| *byte == b'\n');
    let start = (0..=content.len().checked_sub(command.len())?)
        .rev()
        .filter(|start| *start == 0 || content[start - 1] == b'\n')
        .find(|start| content[*start..].starts_with(command) && ends(start + command.len()))?;
    let before = &content[..start.saturating_sub(1)];
    let line = before
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |at| at + 1);
    let is_date = start > 0
        && before[line..]
            .strip_prefix(b"#")
            .is_some_and(|digits| !digits.is_empty() && digits.iter().all(u8::is_ascii_digit));
    let end = (start + command.len() + 1).min(content.len());
    Some(if is_date { line } else { start }..end)
}

pub fn is_saved(content: &[u8], suspect: &Numbered) -> bool {
    last_saved(content, suspect.text).is_some()
}

/// Takes each of the commands out of the history once, where it was written
/// last.
pub fn take_out(path: &Path, program: Program, suspects: &[Numbered]) -> Result<bool, Refusal> {
    let mut edit = |content: &[u8]| {
        let mut left = content.to_vec();
        for suspect in suspects {
            if let Some(place) = last_saved(&left, suspect.text) {
                left.drain(place);
            }
        }
        Ok((left.len() < content.len()).then_some(left))
    };
    save::save(path, program, &AtomicBool::new(false), &mut edit)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(list: &str) -> Vec<(u64, &[u8])> {
        commands(list.as_bytes())
            .into_iter()
            .map(|(number, place)| (number, &list.as_bytes()[place]))
            .collect()
    }

    #[test]
    fn a_line_inside_a_command_starts_no_other() {
        let list = "    9  \u{1f}echo \"a\n   10  ls\n   11  \u{1f}ls\"\n   10* \u{1f}cat <<E\nb\nE\n\n   11  ??ls\n";
        let expected: [(u64, &[u8]); 3] = [
            (9, b"echo \"a\n   10  ls\n   11  \x1fls\""),
            (10, b"cat <<E\nb\nE\n"),
            (11, b"ls"),
        ];
        assert_eq!(numbers(list), expected);
        assert_eq!(numbers("no list\n"), []);
        assert_eq!(numbers("99999999999999999999999  ls\n"), []);
    }

    #[test]
    fn finds_the_last_of_the_same_commands_with_its_date() {
        let content = b"#17\na b\na\n#18\na b\n#19\na b c";
        assert_eq!(last_saved(content, b"a b"), Some(10..18));
        assert_eq!(last_saved(content, b"a b c"), Some(18..27));
        assert_eq!(last_saved(content, b"a"), Some(8..10));
        assert_eq!(last_saved(content, b"b"), None);
        assert_eq!(last_saved(b"", b"a"), None);
    }
}

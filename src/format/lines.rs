use std::ops::Range;

use super::{Entry, Notation, chomped, key_lines, physical};
use crate::program::Program;

/// What the library editline writes above its histories.
const EDITLINE: &[u8] = b"_HiStOrY_V2_";
const PSQL_LINE_BREAK: u8 = 1;

/// One command per line, in the notation that the program and its library for
/// line editing use.
pub(super) fn entries(program: Program, content: &[u8]) -> Vec<Entry> {
    let lines: Vec<Range<usize>> = physical(content).collect();
    let is_editline = lines
        .first()
        .is_some_and(|line| content[line.clone()].trim_ascii_end() == EDITLINE);
    let notation = match program {
        _ if is_editline => Notation::Vis,
        Program::Psql => Notation::Marked(PSQL_LINE_BREAK),
        Program::Node => Notation::Marked(b'\r'),
        Program::Python if !has_windows_line_breaks(content) => Notation::Returns,
        _ => Notation::Plain,
    };
    let mut entries = Vec::new();
    let mut at = usize::from(is_editline);
    while at < lines.len() {
        let count = match notation {
            Notation::Returns => returned_lines(content, &lines[at..]),
            Notation::Plain => key_lines(content, &lines, at),
            _ => 1,
        };
        let last = &lines[at + count - 1];
        entries.push(Entry {
            lines: lines[at].start..last.end,
            body: lines[at].start..chomped(content, last).end,
            line: at + 1,
            time: None,
            stamp: None,
            notation,
            language: program.language(),
        });
        at += count;
    }
    entries
}

/// Whether the carriage returns are there because of the system or an editor,
/// and do not say that a command goes on.
fn has_windows_line_breaks(content: &[u8]) -> bool {
    content
        .split_inclusive(|byte| *byte == b'\n')
        .all(|line| line.ends_with(b"\r\n"))
}

fn returned_lines(content: &[u8], lines: &[Range<usize>]) -> usize {
    let more = lines
        .iter()
        .take_while(|line| content[(*line).clone()].ends_with(b"\r\n"))
        .count();
    (more + 1).min(lines.len())
}

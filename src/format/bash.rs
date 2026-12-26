use std::ops::Range;

use super::{Entry, Notation, chomped, key_lines, number, physical};
use crate::program::Language;
use crate::words;

/// One command per line. With `HISTTIMEFORMAT` a line with the date comes
/// before it, and then a command can take several lines.
pub(super) fn entries(content: &[u8], language: Language) -> Vec<Entry> {
    let lines: Vec<Range<usize>> = physical(content).collect();
    let mut entries = Vec::new();
    let mut stamp: Option<(Range<usize>, Option<i64>)> = None;
    let mut at = 0;
    while at < lines.len() {
        let line = chomped(content, &lines[at]);
        if is_date(&content[line.clone()]) {
            stamp = Some((
                lines[at].clone(),
                number(&content[line.start + 1..line.end]),
            ));
            at += 1;
            continue;
        }
        let count = match &stamp {
            Some((date_line, _)) if date_line.end == lines[at].start => {
                command_lines(content, &lines[at..])
            }
            _ => key_lines(content, &lines, at),
        };
        let last = &lines[at + count - 1];
        let is_first = matches!(&stamp, Some((date_line, _)) if date_line.end == lines[at].start);
        entries.push(Entry {
            lines: lines[at].start..last.end,
            body: lines[at].start..chomped(content, last).end,
            line: at + 1,
            time: stamp
                .as_ref()
                .filter(|_| is_first)
                .and_then(|stamp| stamp.1),
            stamp: stamp.as_ref().map(|stamp| stamp.0.clone()),
            notation: Notation::Plain,
            language,
        });
        at += count;
    }
    entries
}

/// `#` and digits, which is what bash writes with `HISTTIMEFORMAT`.
fn is_date(line: &[u8]) -> bool {
    line.strip_prefix(b"#")
        .is_some_and(|digits| !digits.is_empty() && digits.iter().all(u8::is_ascii_digit))
}

/// How many lines below a date are one command: those that an open quote or a
/// here document needs. Lines that a shell without dates added later follow
/// the last date too, and are commands of their own.
fn command_lines(content: &[u8], lines: &[Range<usize>]) -> usize {
    const LONGEST: usize = 1000;
    let start = lines[0].start;
    let until_date = lines
        .iter()
        .take(LONGEST)
        .take_while(|line| !is_date(&content[chomped(content, line)]))
        .count();
    if !words::is_open(&content[chomped(content, &lines[0])]) {
        return 1;
    }
    (2..=until_date)
        .find(|count| !words::is_open(&content[start..chomped(content, &lines[count - 1]).end]))
        .unwrap_or_else(|| key_lines(content, lines, 0))
}

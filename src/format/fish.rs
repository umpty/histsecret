use std::ops::Range;

use super::{Entry, Notation, Text, chomped, number, physical};
use crate::program::Language;

/// Entries that start with `- cmd: ` and go on with indented lines.
pub(super) fn entries(content: &[u8]) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    for (number_before, line) in physical(content).enumerate() {
        let inner = chomped(content, &line);
        let bytes = &content[inner.clone()];
        if let Some(prefix) = command(bytes) {
            entries.push(entry(
                line,
                inner.start + prefix..inner.end,
                number_before + 1,
                Notation::Fish,
            ));
        } else if let Some(last) = entries
            .last_mut()
            .filter(|last| bytes.starts_with(b" ") && last.notation == Notation::Fish)
        {
            last.lines.end = line.end;
            if let Some(date) = bytes.trim_ascii_start().strip_prefix(b"when:") {
                last.time = number(date.trim_ascii());
            }
        } else {
            entries.push(entry(line, inner, number_before + 1, Notation::Plain));
        }
    }
    entries
}

fn command(line: &[u8]) -> Option<usize> {
    let value = line.strip_prefix(b"- cmd:")?;
    let spaces = value.len() - value.trim_ascii_start().len();
    Some(line.len() - value.len() + spaces)
}

fn entry(lines: Range<usize>, body: Range<usize>, line: usize, notation: Notation) -> Entry {
    Entry {
        lines,
        body,
        line,
        time: None,
        stamp: None,
        notation,
        language: Language::Fish,
    }
}

pub(super) fn decode(raw: &[u8], base: usize) -> Text {
    let mut text = Text::with_capacity(raw.len());
    let mut at = 0;
    while at < raw.len() {
        let (byte, length) = match (raw[at], raw.get(at + 1)) {
            (b'\\', Some(b'n')) => (b'\n', 2),
            (b'\\', Some(b'\\')) => (b'\\', 2),
            (byte, _) => (byte, 1),
        };
        text.push(byte, base + at);
        at += length;
    }
    text.end(base + raw.len())
}

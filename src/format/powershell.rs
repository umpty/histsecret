use super::{Entry, Notation, Text, chomped, physical};
use crate::program::Language;

/// One command per line. A backtick at the end says that the next line belongs
/// to it.
pub(super) fn entries(content: &[u8]) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut lines = physical(content).enumerate();
    while let Some((number, first)) = lines.next() {
        let mut last = first.clone();
        while goes_on(&content[last.clone()]) {
            let Some((_, next)) = lines.next() else { break };
            last = next;
        }
        let end = chomped(content, &last).end;
        let end = end - usize::from(content[first.start..end].ends_with(b"\r"));
        entries.push(Entry {
            lines: first.start..last.end,
            body: first.start..end,
            line: number + 1,
            time: None,
            stamp: None,
            notation: Notation::Backticks,
            language: Language::PowerShell,
        });
    }
    entries
}

fn goes_on(line: &[u8]) -> bool {
    line.ends_with(b"`\n") || line.ends_with(b"`\r\n")
}

pub(super) fn decode(raw: &[u8], base: usize) -> Text {
    let mut text = Text::with_capacity(raw.len());
    let mut at = 0;
    while at < raw.len() {
        let length = match &raw[at..] {
            [b'`', b'\r', b'\n', ..] => 3,
            [b'`', b'\n', ..] => 2,
            _ => 1,
        };
        text.push(if length == 1 { raw[at] } else { b'\n' }, base + at);
        at += length;
    }
    text.end(base + raw.len())
}

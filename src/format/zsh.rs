use super::{Entry, Notation, Text, number, physical};
use crate::program::Language;

/// The byte that zsh puts before one that it uses itself, which is then written
/// with one bit changed.
const META: u8 = 0x83;
const CHANGED_BIT: u8 = 32;

pub(super) fn entries(content: &[u8]) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut lines = physical(content).enumerate();
    while let Some((number, first)) = lines.next() {
        let start = first.start;
        let mut end = first.end;
        while content[..end].ends_with(b"\\\n") && end - start > 1 {
            let Some((_, next)) = lines.next() else { break };
            end = next.end;
        }
        let (prefix, time) = prefix(&content[start..end]);
        entries.push(Entry {
            lines: start..end,
            body: start + prefix..body_end(content, start + prefix, end),
            line: number + 1,
            time,
            stamp: None,
            notation: Notation::Zsh,
            language: Language::Shell,
        });
    }
    entries
}

/// The length of what stands before the command, `: <start>:<seconds>;` or a
/// backslash before a colon, and the date in it.
fn prefix(entry: &[u8]) -> (usize, Option<i64>) {
    if entry.starts_with(b"\\:") {
        return (1, None);
    }
    let digits = |from: usize| {
        let skipped = entry[from..]
            .iter()
            .take_while(|byte| **byte == b' ')
            .count();
        let count = entry[from + skipped..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        (from + skipped, from + skipped + count)
    };
    if entry.first() != Some(&b':') {
        return (0, None);
    }
    let start = digits(1);
    if start.0 == start.1 || entry.get(start.1) != Some(&b':') {
        return (0, None);
    }
    let elapsed = digits(start.1 + 1);
    if elapsed.0 == elapsed.1 || entry.get(elapsed.1) != Some(&b';') {
        return (0, None);
    }
    (elapsed.1 + 1, number(&entry[start.0..start.1]))
}

/// Without the line break, and without the space that zsh adds after a
/// backslash at the end.
fn body_end(content: &[u8], start: usize, end: usize) -> usize {
    let end = end - usize::from(content[start..end].ends_with(b"\n"));
    let body = &content[start..end];
    let spaces = body.iter().rev().take_while(|byte| **byte == b' ').count();
    let is_marked = spaces > 0 && body[..body.len() - spaces].ends_with(b"\\");
    end - usize::from(is_marked)
}

pub(super) fn decode(raw: &[u8], base: usize) -> Text {
    let mut text = Text::with_capacity(raw.len());
    let mut at = 0;
    while at < raw.len() {
        let (byte, length) = match (raw[at], raw.get(at + 1)) {
            (META, Some(next)) => (next ^ CHANGED_BIT, 2),
            (b'\\', Some(b'\n')) => (b'\n', 2),
            (byte, _) => (byte, 1),
        };
        text.push(byte, base + at);
        at += length;
    }
    text.end(base + raw.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::text;

    #[test]
    fn reads_what_zsh_writes() {
        let content = b": 12:3;echo a\\\\ \n: 13:0;b\\\nc\n\\:d\ne\x83\xb9\n: x\n";
        let entries = entries(content);
        let read: Vec<(Option<i64>, usize, Vec<u8>)> = entries
            .iter()
            .map(|entry| (entry.time, entry.line, text(content, entry).bytes))
            .collect();
        assert_eq!(
            read,
            [
                (Some(12), 1, br"echo a\\".to_vec()),
                (Some(13), 2, b"b\nc".to_vec()),
                (None, 4, b":d".to_vec()),
                (None, 5, b"e\x99".to_vec()),
                (None, 6, b": x".to_vec()),
            ]
        );
    }
}

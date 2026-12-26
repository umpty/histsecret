use super::{Entry, Notation, chomped, physical};
use crate::program::Language;

/// Sections that a line with a dot opens. In those with searches and shell
/// commands every line starts with a quote.
pub(super) fn entries(content: &[u8]) -> Vec<Entry> {
    let mut language = Language::Search;
    let mut entries = Vec::new();
    for (number, line) in physical(content).enumerate() {
        let inner = chomped(content, &line);
        let bytes = &content[inner.clone()];
        if bytes.starts_with(b".") {
            language = match bytes {
                b".shell" => Language::Shell,
                _ => Language::Search,
            };
            if [&b".shell"[..], b".search", b".mark", b".less-history-file:"].contains(&bytes) {
                continue;
            }
        }
        entries.push(Entry {
            lines: line,
            body: inner.start + usize::from(bytes.starts_with(b"\""))..inner.end,
            line: number + 1,
            time: None,
            stamp: None,
            notation: Notation::Plain,
            language,
        });
    }
    entries
}

//! How each program writes its history, read into entries that know which bytes
//! of the file they came from.

mod bash;
mod fish;
mod less;
mod lines;
mod powershell;
mod vis;
mod zsh;

use std::ops::Range;

use crate::program::{Language, Program};

/// One command of a history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// The whole lines of the file that this entry takes up.
    pub lines: Range<usize>,
    /// The bytes that hold the command, still in the notation of the file.
    pub body: Range<usize>,
    /// The number of the first line of the command, from 1.
    pub line: usize,
    /// When it was entered, in seconds since 1970.
    pub time: Option<i64>,
    /// A line with a date that this entry shares with the ones below it.
    pub stamp: Option<Range<usize>>,
    pub notation: Notation,
    pub language: Language,
}

/// How the text of a command is written in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Notation {
    Plain,
    Zsh,
    Fish,
    Backticks,
    /// A control character stands for a line break: `\x01` in psql, a carriage
    /// return in node.
    Marked(u8),
    /// Python, which ends every line but the last of a command with `\r\n`.
    Returns,
    /// The library editline, which escapes white space. psql marks line breaks
    /// here too.
    Vis,
}

/// A command as it was typed, with the place in the file of every byte.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Text {
    pub bytes: Vec<u8>,
    /// Where each byte starts in the file, and one more for the end.
    places: Vec<usize>,
}

impl Text {
    fn with_capacity(length: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(length),
            places: Vec::with_capacity(length + 1),
        }
    }

    fn push(&mut self, byte: u8, place: usize) {
        self.bytes.push(byte);
        self.places.push(place);
    }

    fn end(mut self, place: usize) -> Self {
        self.places.push(place);
        self
    }

    /// The bytes of the file that hold this part of the command.
    pub fn in_file(&self, part: &Range<usize>) -> Range<usize> {
        self.places[part.start]..self.places[part.end]
    }
}

/// Splits the content of a history into its entries. Every line that is not
/// part of the layout belongs to one, also when the program itself would
/// ignore it, so that nothing goes unseen.
pub fn entries(program: Program, content: &[u8]) -> Vec<Entry> {
    match program {
        Program::Bash | Program::Ash => bash::entries(content, program.language()),
        Program::Zsh => zsh::entries(content),
        Program::Fish => fish::entries(content),
        Program::PowerShell => powershell::entries(content),
        Program::Less => less::entries(content),
        _ => lines::entries(program, content),
    }
}

/// The command of an entry as it was typed.
pub fn text(content: &[u8], entry: &Entry) -> Text {
    let raw = &content[entry.body.clone()];
    let base = entry.body.start;
    match entry.notation {
        Notation::Zsh => zsh::decode(raw, base),
        Notation::Fish => fish::decode(raw, base),
        Notation::Backticks => powershell::decode(raw, base),
        Notation::Vis => vis::decode(raw, base),
        Notation::Plain | Notation::Marked(_) | Notation::Returns => {
            let mut text = Text::with_capacity(raw.len());
            for (at, byte) in raw.iter().enumerate() {
                match entry.notation {
                    Notation::Marked(mark) if *byte == mark => text.push(b'\n', base + at),
                    Notation::Returns if *byte == b'\r' && raw.get(at + 1) == Some(&b'\n') => {}
                    _ => text.push(*byte, base + at),
                }
            }
            text.end(entry.body.end)
        }
    }
}

/// The lines of the content with their line break.
fn physical(content: &[u8]) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut start = 0;
    std::iter::from_fn(move || {
        if start == content.len() {
            return None;
        }
        let end = content[start..]
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(content.len(), |at| start + at + 1);
        let line = start..end;
        start = end;
        Some(line)
    })
}

/// The line without its line break.
fn chomped(content: &[u8], line: &Range<usize>) -> Range<usize> {
    let end = line.end - usize::from(content[line.clone()].ends_with(b"\n"));
    line.start..end
}

/// Whether a line opens a private key that a line below closes. The lines
/// between belong to it, also in a format that has one command per line.
fn key_lines(content: &[u8], lines: &[Range<usize>], at: usize) -> usize {
    const LONGEST_KEY: usize = 200;
    let opens = |line: &Range<usize>| {
        let line = &content[line.clone()];
        find(line, b"-----BEGIN ").is_some_and(|from| {
            find(&line[from..], b"PRIVATE KEY").is_some() && find(line, b"-----END ").is_none()
        })
    };
    if !opens(&lines[at]) {
        return 1;
    }
    lines[at + 1..]
        .iter()
        .take(LONGEST_KEY)
        .position(|line| find(&content[line.clone()], b"-----END ").is_some())
        .map_or(1, |more| more + 2)
}

pub(crate) fn find(content: &[u8], part: &[u8]) -> Option<usize> {
    content
        .windows(part.len())
        .position(|window| window == part)
}

fn number(digits: &[u8]) -> Option<i64> {
    std::str::from_utf8(digits).ok()?.parse().ok()
}

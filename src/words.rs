//! Splits a command line into commands and words the way a shell does, and
//! remembers where every byte of a word was typed.

use std::ops::Range;

use crate::program::Language;

/// A word without its quotes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Word {
    pub bytes: Vec<u8>,
    /// Where each byte was typed.
    places: Vec<Range<usize>>,
    /// Whether each byte is part of something that the shell replaces, such as
    /// `$NAME` or `$(command)`.
    replaced: Vec<bool>,
    /// Where text from another place starts, in what `printf` makes of words.
    seams: Vec<usize>,
}

impl Word {
    fn push(&mut self, byte: u8, place: Range<usize>, is_replaced: bool) {
        self.bytes.push(byte);
        self.places.push(place);
        self.replaced.push(is_replaced);
    }

    /// Where a part of the word was typed, without quotes around it.
    pub fn typed(&self, part: &Range<usize>) -> Range<usize> {
        self.places[part.start].start..self.places[part.end - 1].end
    }

    /// Whether something between its first and last byte was not taken over.
    pub fn is_quoted_inside(&self) -> bool {
        let all = 0..self.bytes.len();
        !all.is_empty() && self.typed(&all).len() > self.bytes.len()
    }

    /// The places where a part was typed, which are several when it comes from
    /// several words.
    pub fn typed_parts(&self, part: &Range<usize>) -> Vec<Range<usize>> {
        let inside = self.seams.iter().filter(|seam| part.contains(seam));
        let mut from = part.start;
        let mut parts = Vec::new();
        for end in inside.chain([&part.end]) {
            if from < *end {
                parts.push(self.typed(&(from..*end)));
            }
            from = *end;
        }
        parts
    }

    /// What `printf` writes with this word as its format. The format is used
    /// again until no argument is left.
    pub fn printed(&self, arguments: &[Self]) -> Vec<Self> {
        let mut arguments = arguments.iter().peekable();
        let mut texts = Vec::new();
        loop {
            let before = arguments.len();
            texts.push(self.printed_once(&mut arguments));
            if arguments.len() == 0 || arguments.len() == before {
                return texts;
            }
        }
    }

    fn printed_once<'a>(&self, arguments: &mut impl Iterator<Item = &'a Self>) -> Self {
        let mut text = Self::default();
        let mut at = 0;
        while at < self.bytes.len() {
            let rest = &self.bytes[at..];
            let options = |byte: &&u8| byte.is_ascii_digit() || b"-+ #.*'".contains(byte);
            let length = 2 + rest[1..].iter().take_while(options).count();
            let end = at + length;
            match rest {
                [b'%', b'%', ..] => {
                    text.push(b'%', self.typed(&(at..at + 2)), false);
                    at += 2;
                }
                [b'%', ..] if self.bytes.get(end - 1).is_some_and(u8::is_ascii_alphabetic) => {
                    text.seams.push(text.bytes.len());
                    if let Some(argument) = arguments.next() {
                        text.bytes.extend(&argument.bytes);
                        text.places.extend(argument.places.iter().cloned());
                        text.replaced.extend(&argument.replaced);
                    }
                    text.seams.push(text.bytes.len());
                    at = end;
                }
                [b'\\', b'n', ..] => {
                    text.push(b'\n', self.typed(&(at..at + 2)), false);
                    at += 2;
                }
                [byte, ..] => {
                    text.push(*byte, self.places[at].clone(), self.replaced[at]);
                    at += 1;
                }
                [] => {}
            }
        }
        text
    }

    /// How many bytes of a part are as they were typed.
    pub fn literal(&self, part: &Range<usize>) -> usize {
        self.replaced[part.clone()]
            .iter()
            .filter(|is| !**is)
            .count()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Command {
    pub words: Vec<Word>,
    /// The word after `<<<`.
    pub input: Option<Word>,
    /// Whether the output goes to the command below, alone or as a part of
    /// `(a; b)` or `{ a; b; }`.
    pub is_piped: bool,
}

#[derive(Debug, Default)]
pub struct Line {
    pub commands: Vec<Command>,
    /// Commands inside of words, as in `$(command)`.
    pub inner: Vec<Range<usize>>,
    /// Here documents and comments.
    pub prose: Vec<Range<usize>>,
    is_open: bool,
}

/// Whether the text ends inside of a quote or a here document.
pub fn is_open(text: &[u8]) -> bool {
    split(text, Language::Shell).is_open
}

pub fn split(text: &[u8], language: Language) -> Line {
    let mut reader = Reader {
        text,
        at: 0,
        language,
        line: Line::default(),
        command: Command::default(),
        documents: Vec::new(),
        groups: Vec::new(),
        closed: None,
    };
    reader.read();
    reader.line
}

struct Reader<'a> {
    text: &'a [u8],
    at: usize,
    language: Language,
    line: Line,
    command: Command,
    /// The words that end the here documents below this line.
    documents: Vec<Vec<u8>>,
    /// The number of the first command in every group that is open.
    groups: Vec<usize>,
    /// The first command of a group that was closed just now.
    closed: Option<usize>,
}

impl Reader<'_> {
    fn peek(&self, ahead: usize) -> Option<u8> {
        self.text.get(self.at + ahead).copied()
    }

    fn read(&mut self) {
        while let Some(byte) = self.peek(0) {
            match byte {
                b' ' | b'\t' | b'\r' => self.at += 1,
                b'\n' => {
                    self.at += 1;
                    self.closed = None;
                    self.finish(false);
                    self.skip_documents();
                }
                b'|' => {
                    self.at += 1;
                    let is_or = self.peek(0) == Some(b'|');
                    self.at += usize::from(is_or || self.peek(0) == Some(b'&'));
                    let group = self.closed.take();
                    self.finish(!is_or);
                    if let Some(first) = group.filter(|_| !is_or) {
                        let commands = &mut self.line.commands;
                        let last = commands.len();
                        commands[first.min(last)..]
                            .iter_mut()
                            .for_each(|part| part.is_piped = true);
                    }
                }
                b'(' | b')' => {
                    self.at += 1;
                    self.finish(false);
                    if byte == b'(' {
                        self.groups.push(self.line.commands.len());
                    } else {
                        self.closed = self.groups.pop();
                    }
                }
                b';' | b'&' => {
                    self.at += 1;
                    self.finish(false);
                }
                b'<' | b'>' => self.redirect(byte),
                b'#' => {
                    let end = self.text[self.at..]
                        .iter()
                        .position(|byte| *byte == b'\n')
                        .map_or(self.text.len(), |length| self.at + length);
                    self.line.prose.push(self.at..end);
                    self.at = end;
                }
                _ => {
                    let word = self.word();
                    self.closed = None;
                    match word.bytes.as_slice() {
                        b"{" if self.command.words.is_empty() => {
                            self.groups.push(self.line.commands.len());
                        }
                        b"}" if self.command.words.is_empty() => self.closed = self.groups.pop(),
                        _ => self.command.words.push(word),
                    }
                }
            }
        }
        self.finish(false);
        self.line.is_open |= !self.documents.is_empty();
    }

    fn finish(&mut self, is_piped: bool) {
        let mut command = std::mem::take(&mut self.command);
        command.is_piped = is_piped;
        if !command.words.is_empty() || command.input.is_some() {
            self.line.commands.push(command);
        }
    }

    fn redirect(&mut self, sign: u8) {
        let count = self.text[self.at..]
            .iter()
            .take_while(|byte| **byte == sign)
            .count();
        self.at += count;
        if self.peek(0) == Some(b'&') {
            self.at += 1;
        }
        let is_document = sign == b'<' && count == 2 && self.language == Language::Shell;
        if is_document && self.peek(0) == Some(b'-') {
            self.at += 1;
        }
        while matches!(self.peek(0), Some(b' ' | b'\t')) {
            self.at += 1;
        }
        if self.peek(0).is_none_or(|byte| b"\n|;&()<>".contains(&byte)) {
            return;
        }
        let word = self.word();
        if is_document {
            self.documents.push(word.bytes);
        } else if sign == b'<' && count == 3 {
            self.command.input = Some(word);
        }
    }

    fn skip_documents(&mut self) {
        let start = self.at;
        while let Some(end) = self.documents.first() {
            let Some(length) = self.text[self.at..]
                .iter()
                .position(|byte| *byte == b'\n')
                .or(Some(self.text.len() - self.at))
                .filter(|_| self.at < self.text.len())
            else {
                break;
            };
            let line = &self.text[self.at..self.at + length];
            let is_end = line.trim_ascii_start() == end;
            if is_end {
                self.documents.remove(0);
            }
            self.at = (self.at + length + 1).min(self.text.len());
        }
        if self.at > start {
            self.line.prose.push(start..self.at);
        }
    }

    fn word(&mut self) -> Word {
        let mut word = Word::default();
        while let Some(byte) = self.peek(0) {
            match byte {
                b' ' | b'\t' | b'\n' | b'\r' | b'|' | b';' | b'&' | b'(' | b')' | b'<' | b'>' => {
                    break;
                }
                b'\'' => self.single(&mut word),
                b'"' => self.double(&mut word),
                b'$' if self.peek(1) == Some(b'\'') && self.language == Language::Shell => {
                    self.at += 1;
                    self.quoted_escapes(&mut word);
                }
                _ => self.one(&mut word),
            }
        }
        word
    }

    fn escape_byte(&self) -> u8 {
        if self.language == Language::PowerShell {
            b'`'
        } else {
            b'\\'
        }
    }

    /// One byte outside of single quotes, or something that is replaced.
    fn one(&mut self, word: &mut Word) {
        let start = self.at;
        let byte = self.text[start];
        if byte == self.escape_byte() {
            match self.peek(1) {
                Some(b'\n') => self.at += 2,
                Some(next) => {
                    self.at += 2;
                    word.push(next, start..self.at, false);
                }
                None => {
                    self.at += 1;
                    word.push(byte, start..self.at, false);
                }
            }
            return;
        }
        let end = match byte {
            b'$' => self.expansion(),
            b'`' if self.language == Language::Shell => self.backquotes(),
            _ => None,
        };
        let Some(end) = end else {
            self.at += 1;
            word.push(byte, start..self.at, false);
            return;
        };
        for (at, byte) in self.text[start..end].iter().enumerate() {
            word.push(*byte, start + at..start + at + 1, true);
        }
        self.at = end;
    }

    /// The end of what follows a dollar sign.
    fn expansion(&mut self) -> Option<usize> {
        let start = self.at + 1;
        match self.text.get(start)? {
            b'(' => {
                let end = self.closing(start, b'(', b')')?;
                self.line.inner.push(start + 1..end - 1);
                Some(end)
            }
            b'{' => self.closing(start, b'{', b'}'),
            byte if byte.is_ascii_alphabetic() || *byte == b'_' => {
                let is_name = |byte: &&u8| {
                    byte.is_ascii_alphanumeric()
                        || **byte == b'_'
                        || (**byte == b':' && self.language == Language::PowerShell)
                };
                Some(start + self.text[start..].iter().take_while(is_name).count())
            }
            byte if byte.is_ascii_digit() || b"@*#?$!".contains(byte) => Some(start + 1),
            _ => None,
        }
    }

    fn backquotes(&mut self) -> Option<usize> {
        let start = self.at + 1;
        let length = self.text[start..].iter().position(|byte| *byte == b'`')?;
        self.line.inner.push(start..start + length);
        Some(start + length + 1)
    }

    fn closing(&self, start: usize, open: u8, close: u8) -> Option<usize> {
        let mut depth = 0_usize;
        let mut quote = None;
        let mut at = start;
        while let Some(&byte) = self.text.get(at) {
            match quote {
                Some(mark) => quote = quote.filter(|_| byte != mark),
                None if byte == b'\\' => at += 1,
                None if byte == b'\'' || byte == b'"' => quote = Some(byte),
                None if byte == open => depth += 1,
                None if byte == close => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(at + 1);
                    }
                }
                None => {}
            }
            at += 1;
        }
        None
    }

    fn single(&mut self, word: &mut Word) {
        let start = self.at;
        let mut at = start + 1;
        let mut inside = Vec::new();
        loop {
            match (self.text.get(at), self.text.get(at + 1)) {
                (None, _) => break,
                (Some(b'\\'), Some(next @ (b'\'' | b'\\'))) if self.language == Language::Fish => {
                    inside.push((*next, at..at + 2));
                    at += 2;
                }
                (Some(b'\''), Some(b'\'')) if self.language == Language::PowerShell => {
                    inside.push((b'\'', at..at + 2));
                    at += 2;
                }
                (Some(b'\''), _) => {
                    self.at = at + 1;
                    for (byte, place) in inside {
                        word.push(byte, place, false);
                    }
                    return;
                }
                (Some(byte), _) => {
                    inside.push((*byte, at..at + 1));
                    at += 1;
                }
            }
        }
        self.unclosed(word);
    }

    fn double(&mut self, word: &mut Word) {
        let start = self.at;
        let mut inside = Word::default();
        let known = self.line.inner.len();
        self.at += 1;
        while let Some(byte) = self.peek(0) {
            let is_plain_escape = byte == b'\\'
                && self.language != Language::PowerShell
                && !matches!(self.peek(1), Some(b'$' | b'`' | b'"' | b'\\' | b'\n'));
            if byte == b'"' {
                if self.language == Language::PowerShell && self.peek(1) == Some(b'"') {
                    inside.push(b'"', self.at..self.at + 2, false);
                    self.at += 2;
                    continue;
                }
                self.at += 1;
                word.bytes.append(&mut inside.bytes);
                word.places.append(&mut inside.places);
                word.replaced.append(&mut inside.replaced);
                return;
            }
            if is_plain_escape {
                inside.push(byte, self.at..self.at + 1, false);
                self.at += 1;
            } else {
                self.one(&mut inside);
            }
        }
        self.at = start;
        self.line.inner.truncate(known);
        self.unclosed(word);
    }

    /// `$'...'`, where a backslash keeps the quote from closing.
    fn quoted_escapes(&mut self, word: &mut Word) {
        let mut at = self.at + 1;
        let mut inside = Vec::new();
        while let Some(&byte) = self.text.get(at) {
            if byte == b'\'' {
                self.at = at + 1;
                for (byte, place) in inside {
                    word.push(byte, place, false);
                }
                return;
            }
            let length = if byte == b'\\' && at + 1 < self.text.len() {
                2
            } else {
                1
            };
            inside.push((self.text[at + length - 1], at..at + length));
            at += length;
        }
        self.unclosed(word);
    }

    /// Reads on as if the quote was an ordinary character.
    fn unclosed(&mut self, word: &mut Word) {
        self.line.is_open = true;
        word.push(self.text[self.at], self.at..self.at + 1, false);
        self.at += 1;
    }
}

#[cfg(test)]
mod tests;

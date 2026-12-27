//! Finds the secrets in one command.

mod command;
mod name;
mod pair;
mod query;
mod token;
mod value;

use std::ops::Range;

use regex::bytes::{Regex, RegexBuilder};

use crate::format::find;
use crate::program::Language;
use crate::words::{self, Word};
use pair::Place;

/// What kind of secret it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kind {
    /// The same in every version.
    pub id: &'static str,
    pub title: &'static str,
    /// Where a new one is made and this one is made useless.
    pub replace: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The bytes of the command that hold the secret.
    pub place: Range<usize>,
    pub kind: Kind,
    /// Whether nothing else than a secret looks like this.
    pub is_certain: bool,
}

const LONE: Kind = Kind {
    id: "lone-password",
    title: "Password typed as a command",
    replace: "the account it belongs to",
};

/// How deep commands inside of words are read.
const DEEPEST: usize = 4;

/// The secrets of a command, in order and without overlap.
pub fn secrets(text: &[u8], language: Language) -> Vec<Found> {
    let mut found = Vec::new();
    token::find(text, &mut found);
    match language {
        Language::Shell | Language::Fish | Language::PowerShell => {
            shell(text, language, 0, &mut found);
            let start = text.len() - text.trim_ascii_start().len();
            let word = text.trim_ascii();
            if value::is_lone_password(word) && found.is_empty() {
                found.push(Found {
                    place: start..start + word.len(),
                    kind: LONE,
                    is_certain: false,
                });
            }
        }
        Language::Sql => {
            let tokens = found.len();
            code(text, &mut found);
            query::sql(text, &mut found);
            if query::is_question(text) {
                for secret in &mut found[tokens..] {
                    secret.is_certain = false;
                }
            }
        }
        Language::Redis => {
            code(text, &mut found);
            query::redis(text, &mut found);
        }
        Language::Code | Language::Search => code(text, &mut found),
    }
    merge(found)
}

/// Shorter secrets are in ordinary words by chance.
const SHORTEST_COPY: usize = 4;

/// Whether every copy of a value is covered, and not only its own place.
pub fn is_covered_everywhere(value: &[u8]) -> bool {
    value.len() >= SHORTEST_COPY && !value::is_weak(value)
}

/// The places of the secrets and of every other copy of them in the command, also
/// of each word of one that has spaces, in order and without overlap.
pub fn with_copies(text: &[u8], secrets: &[Found]) -> Vec<Range<usize>> {
    let mut places: Vec<Range<usize>> = Vec::new();
    for secret in secrets {
        places.push(secret.place.clone());
        for value in words_of(&text[secret.place.clone()]) {
            let mut from = 0;
            while let Some(at) = find(&text[from..], value) {
                places.push(from + at..from + at + value.len());
                from += at + value.len();
            }
        }
    }
    places.sort_by_key(|place| (place.start, place.end));
    let mut joined: Vec<Range<usize>> = Vec::new();
    for place in places {
        match joined.last_mut() {
            Some(last) if place.start < last.end => last.end = last.end.max(place.end),
            _ => joined.push(place),
        }
    }
    joined
}

/// The secret and its words, without those that are too short or too common to
/// be known by themselves.
pub fn words_of(secret: &[u8]) -> impl Iterator<Item = &[u8]> {
    let has_spaces = secret.iter().any(u8::is_ascii_whitespace);
    std::iter::once(secret)
        .chain(
            secret
                .split(u8::is_ascii_whitespace)
                .filter(move |_| has_spaces),
        )
        .filter(|value| is_covered_everywhere(value))
}

/// Whether a value is so unusual that it is the same secret wherever it stands.
pub fn is_telling(secret: &[u8]) -> bool {
    const SHORTEST: usize = 8;
    secret.len() >= SHORTEST && value::classify(secret, secret.len()) == value::Class::Strong
}

/// The words that are written with quotes or a backslash in them, in which a
/// secret can look different, as in `"kestrel"-9blue`.
pub fn quoted_words(text: &[u8], language: Language) -> Vec<Word> {
    let is_shell = matches!(
        language,
        Language::Shell | Language::Fish | Language::PowerShell
    );
    if !is_shell || !text.iter().any(|byte| b"\"'\\`".contains(byte)) {
        return Vec::new();
    }
    let commands = words::split(text, language).commands;
    let words = commands.into_iter().flat_map(|command| command.words);
    words.filter(Word::is_quoted_inside).collect()
}

/// The place with the quote before or after it, when it has only one of the two.
pub fn with_quotes(text: &[u8], place: Range<usize>) -> Range<usize> {
    for quote in *b"\"'" {
        let is_quote = |at: Option<usize>| at.and_then(|at| text.get(at)) == Some(&quote);
        if text[place.clone()].split(|byte| *byte == quote).count() % 2 == 1 {
            continue;
        }
        if is_quote(place.start.checked_sub(1)) {
            return place.start - 1..place.end;
        }
        if is_quote(Some(place.end)) {
            return place.start..place.end + 1;
        }
    }
    place
}

/// Whether a copy of a secret is one, and not a part of a longer word that has
/// the same letters by chance.
pub fn stands_alone(text: &[u8], place: &Range<usize>) -> bool {
    const UNLIKELY_BY_CHANCE: usize = 10;
    let is_letter = |at: Option<usize>| {
        at.and_then(|at| text.get(at))
            .is_some_and(u8::is_ascii_alphanumeric)
    };
    place.len() >= UNLIKELY_BY_CHANCE
        || !(is_letter(place.start.checked_sub(1)) || is_letter(Some(place.end)))
}

/// Words that look like a secret, although nothing says that they are one. They
/// are not reported, and not shown beside one that is.
pub(crate) fn suspicious_words(text: &[u8]) -> Vec<Range<usize>> {
    let is_end = |byte: &u8| byte.is_ascii_whitespace() || b"\"'`=:,;&?<>|(){}[]@/".contains(byte);
    let mut words = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let length = text[start..]
            .iter()
            .position(is_end)
            .unwrap_or(text.len() - start);
        let word = &text[start..start + length];
        if value::is_random(word) || value::is_lone_password(word) {
            words.push(start..start + length);
        }
        start += length + 1;
    }
    words
}

fn code(text: &[u8], found: &mut Vec<Found>) {
    pair::find(text, Place::Code, ExactSizeIterator::len, found);
}

fn shell(text: &[u8], language: Language, depth: usize, found: &mut Vec<Found>) {
    let line = words::split(text, language);
    let words = line.commands.iter().map(|command| &command.words);
    let patterns: Vec<Vec<bool>> = words.map(|words| command::patterns(words)).collect();
    command::find(&line.commands, &patterns, found);
    for part in &line.prose {
        within(
            &text[part.clone()],
            |range| part.start + range.start..part.start + range.end,
            found,
            |text, found| {
                pair::find(text, Place::Word, ExactSizeIterator::len, found);
            },
        );
        // Commands are kept for later with a # before them.
        let marks = text[part.clone()].iter().take_while(|byte| **byte == b'#');
        let start = part.start + marks.count();
        if start > part.start && depth < DEEPEST {
            within(
                &text[start..part.end],
                |range| start + range.start..start + range.end,
                found,
                |text, found| shell(text, language, depth + 1, found),
            );
        }
    }
    for (command, patterns) in line.commands.iter().zip(&patterns) {
        let places = places(&command.words, depth);
        for output in command::printed(command) {
            printed(text, &output, found);
        }
        assignments(&command.words, language, found);
        if depth == 0 {
            setting(text, &command.words, found);
        }
        fields(&command.words, found);
        for (at, word) in command.words.iter().enumerate() {
            if word.bytes.is_empty() {
                continue;
            }
            within(
                &word.bytes,
                |range| word.typed(&range),
                found,
                |text, found| {
                    let before = found.len();
                    let is_alias = command.words[0].bytes == b"alias";
                    if !is_alias {
                        pair::find(text, places[at], |range| word.literal(range), found);
                    }
                    let outside = found.len();
                    let is_command =
                        text.contains(&b' ') && places[at] != Place::Message && depth < DEEPEST;
                    if is_command {
                        // In `NAME="value"` the value can be a command line, and the
                        // name is not a part of it.
                        let start = match places[at] {
                            Place::Command => 0,
                            _ => command::assigned(text),
                        };
                        within(
                            &text[start..],
                            |range| start + range.start..start + range.end,
                            found,
                            |text, found| shell(text, Language::Shell, depth + 1, found),
                        );
                        query::quoted_sql(text, found);
                    }
                    // The search inside of a command line knows more about it.
                    if is_command && places[at] == Place::Command {
                        for secret in &mut found[before..outside] {
                            secret.is_certain = false;
                        }
                    }
                    if patterns[at] || query::is_question(text) {
                        for secret in &mut found[before..] {
                            secret.is_certain = false;
                        }
                    }
                },
            );
        }
    }
    if depth < DEEPEST {
        for part in &line.inner {
            within(
                &text[part.clone()],
                |range| part.start + range.start..part.start + range.end,
                found,
                |text, found| {
                    shell(text, language, depth + 1, found);
                },
            );
        }
    }
}

/// The names and values in what `printf` writes, line by line.
fn printed(typed: &[u8], text: &Word, found: &mut Vec<Found>) {
    let mut start = 0;
    for line in text.bytes.split(|byte| *byte == b'\n') {
        let place = |range: &Range<usize>| start + range.start..start + range.end;
        let mut inside = Vec::new();
        let literal = |range: &Range<usize>| text.literal(&place(range));
        pair::find(line, Place::Word, literal, &mut inside);
        for secret in inside {
            let is_text =
                |place: &Range<usize>| typed[place.clone()].iter().any(u8::is_ascii_alphanumeric);
            let parts = text.typed_parts(&place(&secret.place)).into_iter();
            found.extend(parts.filter(is_text).map(|place| Found { place, ..secret }));
        }
        start += line.len() + 1;
    }
}

/// What each word of a command is: a command line for another shell, a message,
/// or anything else.
fn places(words: &[Word], depth: usize) -> Vec<Place> {
    let shells = command::shells(words);
    let is_said = command::says(words);
    let mut before: &[u8] = b"";
    words
        .iter()
        .enumerate()
        .map(|(at, word)| {
            let is_script =
                before.starts_with(b"-") && !before.starts_with(b"--") && before.ends_with(b"c");
            let is_command =
                is_script || before == b"--command" || shells.is_some_and(|start| at > start);
            let place = if is_said || [&b"-m"[..], b"--message", b"-am"].contains(&before) {
                Place::Message
            } else if is_command && depth < DEEPEST && word.bytes.contains(&b' ') {
                Place::Command
            } else {
                Place::Word
            };
            before = &word.bytes;
            place
        })
        .collect()
}

/// `password: value` and `password = value` on a line of their own, as a here
/// document leaves them in a history that has every line as a command.
fn setting(text: &[u8], words: &[Word], found: &mut Vec<Found>) {
    let mut words = words.iter().skip_while(|word| word.bytes == b"-");
    let Some((name, next)) = words.next().zip(words.next()) else {
        return;
    };
    let is_name = |name: &[u8]| {
        !name.is_empty()
            && name
                .iter()
                .all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(byte))
    };
    let value = match name.bytes.strip_suffix(b":") {
        Some(_) => Some(next),
        None if next.bytes == b"=" || next.bytes == b":" => words.next(),
        None => None,
    };
    let bare = name.bytes.strip_suffix(b":").unwrap_or(&name.bytes);
    if let Some(value) = value.filter(|value| is_name(bare) && !value.bytes.is_empty()) {
        let typed = value.typed(&(0..value.bytes.len()));
        let line = text[typed.end..]
            .iter()
            .position(|byte| *byte == b'\n')
            .map_or(text.len(), |length| typed.end + length);
        let rest = text[typed.end..line].trim_ascii_end();
        let is_whole = rest.is_empty() || rest == b"\"" || rest == b"'";
        let end = if is_whole {
            typed.end
        } else {
            typed.end + rest.len()
        };
        pair::setting(bare, value, typed.start..end, found);
    }
}

/// `{\"password\": \"value\"}` without quotes around it, which are two words.
fn fields(words: &[Word], found: &mut Vec<Found>) {
    for pair in words.windows(2) {
        let [name, value] = pair else { continue };
        let name = name.bytes.strip_suffix(b"\":").and_then(|start| {
            let quote = start.iter().rposition(|byte| *byte == b'"')?;
            Some(&start[quote + 1..])
        });
        let text = value.bytes.strip_prefix(b"\"");
        let length = text.and_then(|text| text.iter().position(|byte| *byte == b'"'));
        if let (Some(name), Some(length)) = (name, length) {
            pair::field(name, value, 1..length + 1, found);
        }
    }
}

/// Looks at a part of the text and reports the places in the whole.
fn within(
    text: &[u8],
    outer: impl Fn(Range<usize>) -> Range<usize>,
    found: &mut Vec<Found>,
    look: impl FnOnce(&[u8], &mut Vec<Found>),
) {
    let mut inside = Vec::new();
    look(text, &mut inside);
    found.extend(inside.into_iter().map(|mut secret| {
        secret.place = outer(secret.place);
        secret
    }));
}

/// `set -x NAME value` in fish and `$env:NAME = "value"` in PowerShell, which
/// are three words instead of one.
fn assignments(words: &[Word], language: Language, found: &mut Vec<Found>) {
    let parts = match (language, words) {
        (Language::Fish, [set, rest @ ..]) if set.bytes == b"set" => {
            let mut rest = rest.iter().skip_while(|word| word.bytes.starts_with(b"-"));
            rest.next().zip(rest.next())
        }
        (Language::PowerShell, [name, equals, value, ..]) if equals.bytes == b"=" => {
            Some((name, value))
        }
        _ => None,
    };
    if let Some((name, value)) = parts {
        let name = name.bytes.strip_prefix(b"$").unwrap_or(&name.bytes);
        pair::assignment(name, value, found);
    }
}

/// Joins what overlaps. The first of two that say the same place is the more
/// specific one, because the lists are searched in that order.
pub(crate) fn merge(mut found: Vec<Found>) -> Vec<Found> {
    let mut merged: Vec<Found> = Vec::new();
    found.retain(|secret| !secret.place.is_empty());
    found.sort_by_key(|secret| secret.place.start);
    for secret in found {
        match merged.last_mut() {
            Some(last) if secret.place.start < last.place.end => {
                last.place.end = last.place.end.max(secret.place.end);
                if secret.is_certain && !last.is_certain {
                    last.is_certain = true;
                    last.kind = secret.kind;
                }
            }
            _ => merged.push(secret),
        }
    }
    merged
}

/// A pattern for bytes. All of them are constants of this program.
fn pattern(text: &str) -> Regex {
    RegexBuilder::new(text)
        .unicode(false)
        .build()
        .expect("every pattern is a constant that a test compiles")
}

#[cfg(test)]
mod tests;

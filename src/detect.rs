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
            code(text, &mut found);
            query::sql(text, &mut found);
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

/// The places of the secrets and of every other copy of them in the command,
/// in order and without overlap.
pub fn with_copies(text: &[u8], secrets: &[Found]) -> Vec<Range<usize>> {
    let mut places: Vec<Range<usize>> = Vec::new();
    for secret in secrets {
        places.push(secret.place.clone());
        let value = &text[secret.place.clone()];
        let mut from = 0;
        while is_covered_everywhere(value)
            && let Some(at) = find(&text[from..], value)
        {
            places.push(from + at..from + at + value.len());
            from += at + value.len();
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

/// Whether a value is so unusual that it is the same secret wherever it stands.
pub fn is_telling(secret: &[u8]) -> bool {
    const SHORTEST: usize = 8;
    secret.len() >= SHORTEST && value::classify(secret, secret.len()) == value::Class::Strong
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
    pair::find(text, pair::Place::Code, ExactSizeIterator::len, found);
}

fn shell(text: &[u8], language: Language, depth: usize, found: &mut Vec<Found>) {
    let line = words::split(text, language);
    command::find(&line.commands, found);
    for part in &line.prose {
        within(
            &text[part.clone()],
            |range| part.start + range.start..part.start + range.end,
            found,
            |text, found| {
                pair::find(text, pair::Place::Word, ExactSizeIterator::len, found);
            },
        );
    }
    for command in &line.commands {
        let is_message = |at: usize| {
            at.checked_sub(1).is_some_and(|before| {
                [&b"-m"[..], b"--message", b"-am"].contains(&command.words[before].bytes.as_slice())
            })
        };
        assignments(&command.words, language, found);
        for (at, word) in command.words.iter().enumerate() {
            if word.bytes.is_empty() {
                continue;
            }
            within(
                &word.bytes,
                |range| word.typed(&range),
                found,
                |text, found| {
                    pair::find(text, pair::Place::Word, |range| word.literal(range), found);
                    let is_command = text.contains(&b' ') && !is_message(at) && depth < DEEPEST;
                    if is_command {
                        shell(text, Language::Shell, depth + 1, found);
                        query::sql(text, found);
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
    let Some((name, value)) = parts.filter(|(_, value)| !value.bytes.is_empty()) else {
        return;
    };
    let mut joined = name
        .bytes
        .strip_prefix(b"$")
        .unwrap_or(&name.bytes)
        .to_vec();
    joined.push(b'=');
    let start = joined.len();
    joined.extend_from_slice(&value.bytes);
    let mut inside = Vec::new();
    let shifted = |range: &Range<usize>| range.start.saturating_sub(start)..range.end - start;
    pair::find(
        &joined,
        pair::Place::Word,
        |range| value.literal(&shifted(range)),
        &mut inside,
    );
    found.extend(
        inside
            .into_iter()
            .filter(|secret| secret.place.start >= start)
            .map(|mut secret| {
                secret.place = value.typed(&shifted(&secret.place));
                secret
            }),
    );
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

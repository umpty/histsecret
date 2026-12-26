//! Secrets that are known by their place in the command line of a program.

mod places;

use std::collections::HashMap;
use std::ops::Range;
use std::sync::OnceLock;

use super::name::{self, Hint};
use super::value::{self, Class};
use super::{Found, Kind};
use crate::words::{Command, Word};
use places::{OPTION, OPTIONS, PROGRAMS, Program, READERS};

/// Words before the name of a program that is not started there.
const NOT_RUN: [&str; 18] = [
    "-iname", "-name", "-path", "disable", "enable", "grep", "install", "man", "pgrep", "pkill",
    "purge", "remove", "restart", "start", "status", "stop", "whereis", "which",
];

/// Where in a word the secret is.
#[derive(Clone, Copy)]
enum Part {
    All,
    After(u8),
    Source,
}

pub(super) fn find(commands: &[Command], found: &mut Vec<Found>) {
    for (at, command) in commands.iter().enumerate() {
        options(command, found);
        settings(command, found);
        for (start, word) in command.words.iter().enumerate() {
            let is_run = start.checked_sub(1).is_none_or(|before| {
                !NOT_RUN
                    .iter()
                    .any(|word| word.as_bytes() == command.words[before].bytes)
            });
            if !is_run {
                continue;
            }
            let name = base_name(&word.bytes);
            for program in programs(name) {
                for place in program.places.split(' ') {
                    let words = &command.words[start + 1..];
                    look(place, words, program, found);
                }
            }
        }
        input(commands, at, found);
    }
}

/// The entries for the name of a program. Every word of every command is looked
/// up, so the names are not searched one by one.
fn programs(name: &[u8]) -> impl Iterator<Item = &'static Program> {
    static NAMES: OnceLock<HashMap<&[u8], Vec<&Program>>> = OnceLock::new();
    let names = NAMES.get_or_init(|| {
        let mut names: HashMap<&[u8], Vec<&Program>> = HashMap::new();
        for program in &PROGRAMS {
            for name in program.names.split(' ') {
                names.entry(name.as_bytes()).or_default().push(program);
            }
        }
        names
    });
    names.get(name).into_iter().flatten().copied()
}

fn is_one_of(name: &[u8], names: &str) -> bool {
    names.split(' ').any(|known| known.as_bytes() == name)
}

fn base_name(word: &[u8]) -> &[u8] {
    let name = word.rsplit(|byte| *byte == b'/').next().unwrap_or(word);
    name.strip_suffix(b".exe").unwrap_or(name)
}

fn look(place: &str, words: &[Word], program: &Program, found: &mut Vec<Found>) {
    let kind = program.kind;
    let (place, words) = match place.split_once('>') {
        Some((before, place)) => match words
            .iter()
            .position(|word| word.bytes == before.as_bytes())
        {
            Some(at) => (place, &words[at + 1..]),
            None => return,
        },
        None => (place, words),
    };
    if let Some((before, number)) = place.split_once('+') {
        return position(before, number, words, kind, found);
    }
    let is_other = |word: &[u8]| {
        program.places.split(' ').any(|other| {
            let other = other.trim_end_matches(['^', '=', ':', '%', ',', '~', '!']);
            other.len() > 2 && word.starts_with(other.as_bytes())
        })
    };
    let (option, part, is_attached) = match place.as_bytes() {
        [.., b'^' | b'='] => (&place[..place.len() - 1], Part::All, true),
        [.., sign @ (b':' | b'%' | b',')] => (&place[..place.len() - 1], Part::After(*sign), false),
        [.., b'~'] => (&place[..place.len() - 1], Part::Source, false),
        [.., b'!'] => (&place[..place.len() - 1], Part::All, false),
        _ => (place, Part::All, false),
    };
    let is_short = option.len() == 2 && option.starts_with('-');
    let mut words = words.iter();
    while let Some(word) = words.next() {
        if word.bytes == b"--" {
            break;
        }
        if word.bytes == option.as_bytes() || (is_short && ends_group(&word.bytes, option)) {
            if !is_attached && let Some(next) = words.next() {
                report(next, 0..next.bytes.len(), part, kind, found);
            }
        } else if let Some(rest) = word.bytes.strip_prefix(option.as_bytes()) {
            let start = option.len();
            if rest.starts_with(b"=") && !is_short {
                report(word, start + 1..word.bytes.len(), part, kind, found);
            } else if place.ends_with('^')
                || (is_short && !place.ends_with('!') && !is_other(&word.bytes))
            {
                report(word, start..word.bytes.len(), part, kind, found);
            }
        }
    }
}

/// `-sSu` is `-s -S -u` in curl, and the next word belongs to the last.
fn ends_group(word: &[u8], option: &str) -> bool {
    const WITHOUT_VALUE: &[u8] = b"sSkLvifgnNOIGjJ0246#";
    option == "-u"
        && word.len() > 2
        && word.starts_with(b"-")
        && word.ends_with(b"u")
        && word[1..word.len() - 1]
            .iter()
            .all(|byte| WITHOUT_VALUE.contains(byte))
}

fn position(before: &str, number: &str, words: &[Word], kind: Kind, found: &mut Vec<Found>) {
    let words = if before.is_empty() {
        words
    } else {
        match words
            .iter()
            .position(|word| word.bytes == before.as_bytes())
        {
            Some(at) => &words[at + 1..],
            None => return,
        }
    };
    if number.starts_with('=') {
        for word in words {
            let Some(at) = word
                .bytes
                .iter()
                .rposition(|byte| *byte == b'=')
                .and_then(|_| {
                    let from = usize::from(word.bytes.starts_with(b"--from-literal=")) * 15;
                    word.bytes[from..]
                        .iter()
                        .position(|byte| *byte == b'=')
                        .map(|at| from + at)
                })
            else {
                continue;
            };
            let name = &word.bytes[..at];
            if name.starts_with(b"--") && !name.starts_with(b"--from-literal=") {
                continue;
            }
            let before = found.len();
            report(word, at + 1..word.bytes.len(), Part::All, kind, found);
            if number.ends_with('?') {
                found[before..]
                    .iter_mut()
                    .for_each(|found| found.is_certain = false);
            }
        }
        return;
    }
    let Ok(number) = number.parse::<usize>() else {
        return;
    };
    let is_argument = |at: &usize| {
        let has_value = |word: &Word| word.bytes == b"-salt" || word.bytes == b"-in";
        !words[*at].bytes.starts_with(b"-")
            && !at
                .checked_sub(1)
                .is_some_and(|before| has_value(&words[before]))
    };
    if let Some(at) = (0..words.len()).filter(is_argument).nth(number - 1) {
        report(&words[at], 0..words[at].bytes.len(), Part::All, kind, found);
    }
}

fn report(word: &Word, range: Range<usize>, part: Part, kind: Kind, found: &mut Vec<Found>) {
    let value = &word.bytes[range.clone()];
    let range = match part {
        Part::All => range,
        Part::After(sign) => match value.iter().position(|byte| *byte == sign) {
            Some(at) => range.start + at + 1..range.end,
            None => return,
        },
        Part::Source => match value.strip_prefix(b"pass:") {
            Some(_) => range.start + 5..range.end,
            None => return,
        },
    };
    add(word, &range, kind, found);
}

fn add(word: &Word, range: &Range<usize>, kind: Kind, found: &mut Vec<Found>) {
    if range.is_empty() {
        return;
    }
    let class = value::classify(&word.bytes[range.clone()], word.literal(range));
    if class != Class::Nothing {
        found.push(Found {
            place: word.typed(range),
            kind,
            is_certain: class > Class::Weak,
        });
    }
}

/// `--password secret` and `--token=secret` of any program.
fn options(command: &Command, found: &mut Vec<Found>) {
    let mut words = command.words.iter().skip(1).peekable();
    while let Some(word) = words.next() {
        let Some((option, dashes)) = option(&word.bytes) else {
            continue;
        };
        let name_length = option
            .iter()
            .position(|byte| *byte == b'=')
            .unwrap_or(option.len());
        let is_known = OPTIONS.iter().any(|known| {
            known
                .as_bytes()
                .eq_ignore_ascii_case(&option[..name_length])
        });
        if !is_known {
            continue;
        }
        let (word, range) = if name_length < option.len() {
            (word, name_length + dashes + 1..word.bytes.len())
        } else {
            match words.peek() {
                Some(next) if !next.bytes.starts_with(b"-") => (*next, 0..next.bytes.len()),
                _ => continue,
            }
        };
        if range.is_empty() {
            continue;
        }
        let class = value::classify(&word.bytes[range.clone()], word.literal(&range));
        if class != Class::Nothing {
            let is_certain = class == Class::Strong;
            found.push(Found {
                place: word.typed(&range),
                kind: OPTION,
                is_certain,
            });
        }
    }
}

/// A long option without its dashes, and how many there were. PowerShell and
/// Java use one. openssl has `-pass`, where a source of the password follows.
fn option(word: &[u8]) -> Option<(&[u8], usize)> {
    match word.strip_prefix(b"--") {
        Some(option) => Some((option, 2)),
        None => word
            .strip_prefix(b"-")
            .filter(|option| {
                option.len() > 2 && !option.starts_with(b"pass:") && *option != b"pass"
            })
            .map(|option| (option, 1)),
    }
}

/// `npm config set //registry/:_authToken secret`.
fn settings(command: &Command, found: &mut Vec<Found>) {
    let words = &command.words;
    let Some(start) = words
        .iter()
        .position(|word| word.bytes == b"set" || word.bytes == b"config")
        .filter(|at| *at > 0)
    else {
        return;
    };
    for pair in words[start + 1..].windows(2) {
        let [name, value] = pair else { continue };
        let is_value = !value.bytes.is_empty() && !value.bytes.starts_with(b"-");
        if is_value && name::hint(&name.bytes) == Some(Hint::Clear) {
            let range = 0..value.bytes.len();
            let class = value::classify(&value.bytes, value.literal(&range));
            if class == Class::Strong {
                found.push(Found {
                    place: value.typed(&range),
                    kind: OPTION,
                    is_certain: true,
                });
            }
        }
    }
}

/// `echo secret | program` and `program <<< secret`.
fn input(commands: &[Command], at: usize, found: &mut Vec<Found>) {
    let command = &commands[at];
    let Some(kind) = reads_secret(command) else {
        return;
    };
    let is_list = command
        .words
        .iter()
        .any(|word| base_name(&word.bytes) == b"chpasswd");
    let part = if is_list {
        Part::After(b':')
    } else {
        Part::All
    };
    if let Some(word) = &command.input {
        report(word, 0..word.bytes.len(), part, kind, found);
    }
    let Some(before) = at
        .checked_sub(1)
        .map(|at| &commands[at])
        .filter(|before| before.is_piped)
    else {
        return;
    };
    let is_print = before
        .words
        .first()
        .is_some_and(|word| [&b"echo"[..], b"printf", b"print"].contains(&base_name(&word.bytes)));
    if is_print
        && before.words.len() > 1
        && let Some(last) = before.words.last()
    {
        let end = last
            .bytes
            .strip_suffix(b"\\n")
            .map_or(last.bytes.len(), <[u8]>::len);
        report(last, 0..end, part, kind, found);
    }
}

fn reads_secret(command: &Command) -> Option<Kind> {
    let words = &command.words;
    READERS.iter().find_map(|(names, options, kind)| {
        let at = words
            .iter()
            .position(|word| is_one_of(base_name(&word.bytes), names))?;
        let has_option = options.is_empty()
            || words[at..]
                .iter()
                .any(|word| is_one_of(&word.bytes, options));
        has_option.then_some(*kind)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_places_of_every_program_can_be_read() {
        for program in &PROGRAMS {
            for place in program.places.split(' ') {
                let place = place.rsplit('>').next().unwrap();
                match place.split_once('+') {
                    Some((_, number)) => {
                        assert!(number.starts_with('=') || number.parse::<usize>().unwrap() > 0);
                    }
                    None => assert!(place.starts_with(['-', '/']), "{place}"),
                }
            }
        }
    }
}

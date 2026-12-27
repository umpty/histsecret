//! Secrets that are known by the name before them, as in `PASSWORD=...`, in a
//! header or in the address of a server.

use std::ops::Range;
use std::sync::OnceLock;

use regex::bytes::Regex;

use super::name::{self, Hint};
use super::value::{self, Class};
use super::{Found, Kind, pattern};
use crate::words::Word;

const OWNER: &str = "the account it belongs to";
const NAMED: Kind = Kind {
    id: "named-secret",
    title: "Secret with a name",
    replace: OWNER,
};
const HEADER: Kind = Kind {
    id: "authorization",
    title: "Password or token in a header",
    replace: OWNER,
};
const ADDRESS: Kind = Kind {
    id: "url-password",
    title: "Password in an address",
    replace: OWNER,
};

const HEADER_NAME: &[u8] = b"authorization";

/// What surrounds a pair, which decides how far a value without quotes goes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Place {
    /// The word of a command line, without its quotes. A value goes on to the end
    /// of the line, because a password can have spaces in it.
    Word,
    /// As a word, but written about a change, where `password: handling` is no
    /// secret, and nothing is certain.
    Message,
    /// A command line inside of a word, where a space ends a value.
    Command,
    /// Program code, where a value without quotes is the name of a variable.
    Code,
}

/// Variables that a program takes its password from, whatever it looks like.
fn is_read_by_a_program(name: &[u8]) -> bool {
    [
        &b"PGPASSWORD"[..],
        b"MYSQL_PWD",
        b"SSHPASS",
        b"REDISCLI_AUTH",
    ]
    .contains(&name)
}

/// Whether a value beside such a name is certainly a secret, or possibly one, or
/// nothing.
fn judge(name: &[u8], value: &[u8], literal: usize, hint: Hint) -> Option<bool> {
    const SHORTEST: usize = 4;
    let class = value::classify(value, literal);
    let class = value::template(value).map_or(class, |template| template.min(class));
    let is_password = || is_read_by_a_program(name) || value::is_numbered_password(name, value);
    let is_certain = hint == Hint::Clear
        && (class == Class::Strong || (class == Class::Plain && is_password()))
        && !(name.to_ascii_lowercase().ends_with(b"secret") && value::is_resource(value));
    let is_possible = match hint {
        Hint::Clear => value.len() >= SHORTEST,
        Hint::Vague => value::is_random(value),
    };
    (class > Class::Nothing && (is_certain || is_possible)).then_some(is_certain)
}

/// A name and its value that are words of their own.
pub(super) fn assignment(name: &[u8], value: &Word, found: &mut Vec<Found>) {
    field(name, value, 0..value.bytes.len(), found);
}

/// A name and its value, which is a part of a word.
pub(super) fn field(name: &[u8], word: &Word, value: Range<usize>, found: &mut Vec<Found>) {
    let Some(hint) = name::hint(name).filter(|_| !value.is_empty()) else {
        return;
    };
    let literal = word.literal(&value);
    if let Some(is_certain) = judge(name, &word.bytes[value.clone()], literal, hint) {
        found.push(Found {
            place: word.typed(&value),
            kind: NAMED,
            is_certain,
        });
    }
}

/// A name and its value on a line of their own. `place` goes to the end of the
/// line.
pub(super) fn setting(name: &[u8], value: &Word, place: Range<usize>, found: &mut Vec<Found>) {
    let first = 0..space_after(&value.bytes, 0);
    let Some(hint) = name::hint(name).filter(|_| !first.is_empty()) else {
        return;
    };
    let literal = value.literal(&first);
    if let Some(is_certain) = judge(name, &value.bytes[first], literal, hint) {
        found.push(Found {
            place,
            kind: NAMED,
            is_certain,
        });
    }
}

/// `literal` tells how many bytes of a part are as they were typed.
pub(super) fn find(
    text: &[u8],
    place: Place,
    literal: impl Fn(&Range<usize>) -> usize,
    found: &mut Vec<Found>,
) {
    if !text.iter().any(|byte| b":=,<".contains(byte)) {
        return;
    }
    let mut add = |name: &[u8], range: Range<usize>, whole: Range<usize>, kind, hint| {
        if range.is_empty() {
            return;
        }
        let own = range.start..next_pair(text, &range);
        let first = first_value(text, own.clone());
        // What looks like another pair can be the rest of a password.
        let judged = judge(name, &text[first.clone()], literal(&first), hint)
            .or_else(|| judge(name, &text[own.clone()], literal(&own), hint).map(|_| false));
        if let Some(is_certain) = judged {
            found.push(Found {
                place: whole,
                kind,
                is_certain: is_certain && place != Place::Message,
            });
        }
    };
    addresses(text, place, &mut add);
    headers(text, place, &mut add);
    elements(text, &mut add);
    if matches!(place, Place::Word | Place::Message) && whole(text, &mut add) {
        return;
    }
    let has_spaces = text.contains(&b' ');
    let mut from = 0;
    while let Some(pair) = pairs().captures_at(text, from) {
        let (Some(name), Some(value)) = (pair.get(1), pair.get(3)) else {
            break;
        };
        let is_quoted = matches!(value.as_bytes().first(), Some(b'"' | b'\'')) && value.len() > 1;
        from = if is_quoted {
            value.end()
        } else {
            value.start()
        };
        // `arn:aws:secretsmanager:eu-west-1:1234:secret:name`
        let is_part_of_a_name = name.start() > 0
            && text[name.start() - 1] == b':'
            && pair.get(2).is_some_and(|sign| sign.as_bytes() == b":");
        // `test_token.py::test_password`
        let is_path = text[..value.start()].ends_with(b"::") || value.as_bytes().starts_with(b":");
        // `expect "password:"; send "..."`
        let is_after_text = text[value.start()] == b'"'
            && text[value.start() - 1] == b':'
            && text[..value.start()].split(|byte| *byte == b'"').count() % 2 == 0;
        // The user of an address, which is looked at as a whole.
        let is_user = text[..name.start()].ends_with(b"://");
        // `registry/token:v2`, the tag of an image.
        let is_user = is_user
            || (matches!(text[..name.start()], [.., before, b'/'] if before.is_ascii_alphanumeric())
                && text[name.end()..].starts_with(b":"));
        let is_other = is_part_of_a_name || is_path || is_after_text || is_user;
        let Some(hint) = name::hint(name.as_bytes()).filter(|_| !is_other) else {
            continue;
        };
        if is_quoted {
            let inside = value.start() + 1..value.end() - 1;
            add(name.as_bytes(), inside.clone(), inside, NAMED, hint);
        } else if place != Place::Code {
            let first = value.start()..space_after(text, value.end());
            let is_sentence = has_spaces
                && value::classify(&text[first.clone()], first.len()) < Class::Strong
                && (place != Place::Word || !name::is_password(name.as_bytes()));
            if !is_sentence {
                let all = first.start..value_end(text, first.clone(), place);
                from = all.end;
                add(name.as_bytes(), first, all, NAMED, hint);
            }
        }
    }
}

/// Where another pair starts in a value, as in `password=value,user=me`. What it
/// looks like is judged without that, although it can be a part of a password too.
fn next_pair(text: &[u8], value: &Range<usize>) -> usize {
    static FORM: OnceLock<Regex> = OnceLock::new();
    let form = FORM.get_or_init(|| pattern(r"[,;&?!]\s*[A-Za-z_][\w.-]*="));
    form.find(&text[value.clone()])
        .filter(|next| next.start() > 0)
        .map_or(value.end, |next| value.start + next.start())
}

/// `secret` in `Token=secret;`, which is a pair itself.
fn first_value(text: &[u8], value: Range<usize>) -> Range<usize> {
    static FORM: OnceLock<Regex> = OnceLock::new();
    let form = FORM.get_or_init(|| pattern(r"^(?:[A-Za-z_][\w.-]*=)?([^=].*?)[,;]*$"));
    form.captures(&text[value.clone()])
        .and_then(|parts| parts.get(1))
        .map_or(value.clone(), |part| {
            value.start + part.start()..value.start + part.end()
        })
}

/// `<password>value</password>`.
fn elements(text: &[u8], add: &mut impl FnMut(&[u8], Range<usize>, Range<usize>, Kind, Hint)) {
    static FORM: OnceLock<Regex> = OnceLock::new();
    if crate::format::find(text, b"</").is_none() {
        return;
    }
    let form = FORM.get_or_init(|| pattern(r"<([A-Za-z][\w:.-]*)>([^<]+)</"));
    for element in form.captures_iter(text) {
        if let (Some(name), Some(value)) = (element.get(1), element.get(2))
            && let Some(hint) = name::hint(name.as_bytes())
        {
            add(name.as_bytes(), value.range(), value.range(), NAMED, hint);
        }
    }
}

/// `NAME=value` where the value is the whole rest of the word.
fn whole(word: &[u8], add: &mut impl FnMut(&[u8], Range<usize>, Range<usize>, Kind, Hint)) -> bool {
    let start = if [&b"--"[..], b"-D", b"-e", b"-P"]
        .iter()
        .any(|option| word.starts_with(option))
    {
        2
    } else {
        usize::from(word.starts_with(b"-"))
    };
    let Some(length) = word[start..].iter().position(|byte| *byte == b'=') else {
        return false;
    };
    let name = &word[start..start + length];
    let is_name = !name.is_empty()
        && name
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_-.:/@".contains(byte));
    if !is_name {
        return false;
    }
    let value = start + length + 1..word.len();
    match name::hint(name) {
        Some(hint) => add(name, value.clone(), value, NAMED, hint),
        // `connection=user=me;password=...`
        None if pairs().is_match(&word[value]) => return false,
        None => {}
    }
    true
}

fn space_after(text: &[u8], end: usize) -> usize {
    text[end..]
        .iter()
        .position(u8::is_ascii_whitespace)
        .map_or(text.len(), |length| end + length)
}

/// Where a value without quotes ends, of which `first` is the part before a
/// space. What follows an ampersand, a comma or a space can be something else or
/// the rest of the password, and nothing tells which, so all of the line is
/// taken, or all up to the quote that was opened before it.
fn value_end(text: &[u8], first: Range<usize>, place: Place) -> usize {
    if place == Place::Command {
        return first.end;
    }
    let start = text[..first.start]
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |at| at + 1);
    let end = text[first.end..]
        .iter()
        .position(|byte| *byte == b'\n')
        .map_or(text.len(), |length| first.end + length);
    let is_edge = |at: Option<usize>, others: &[u8]| {
        at.and_then(|at| text.get(at))
            .is_none_or(|byte| byte.is_ascii_whitespace() || others.contains(byte))
    };
    let mut quote = None;
    for (at, &byte) in text.iter().enumerate().take(first.start).skip(start) {
        if quote == Some(byte) {
            quote = None;
        } else if quote.is_none()
            && (byte == b'"' || byte == b'\'')
            && is_edge(at.checked_sub(1), b"=(:")
        {
            quote = Some(byte);
        }
    }
    quote
        .and_then(|quote| {
            (first.start..end).find(|at| text[*at] == quote && is_edge(Some(at + 1), b";|&)>"))
        })
        .unwrap_or(end)
}

fn pairs() -> &'static Regex {
    static PAIRS: OnceLock<Regex> = OnceLock::new();
    PAIRS.get_or_init(|| {
        pattern(
            r#"([A-Za-z_][\w.-]{0,80})\\?["']?\]?\s{0,3}(=>|:=|=|:)\s{0,3}("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*'|[^\s"',;&?(){}\[\]<>|]+)"#,
        )
    })
}

/// `scheme://user:password@host`, up to the last at sign, because a password
/// can have one too. A word that is an address can also have a space in it.
fn addresses(
    text: &[u8],
    place: Place,
    add: &mut impl FnMut(&[u8], Range<usize>, Range<usize>, Kind, Hint),
) {
    static INSIDE: OnceLock<Regex> = OnceLock::new();
    static ALONE: OnceLock<Regex> = OnceLock::new();
    if crate::format::find(text, b"://").is_none() || !text.contains(&b'@') {
        return;
    }
    let inside = INSIDE
        .get_or_init(|| pattern(r#"[A-Za-z][A-Za-z0-9+.-]*://([^\s/:@"'<>]*):([^\s"'<>]+)@"#));
    let alone = ALONE.get_or_init(|| {
        pattern(r"^(?:[\w-]+=)?[A-Za-z][A-Za-z0-9+.-]*://([^\s/:@]*):([^\n]+)@[^\s@]*$")
    });
    let forms = [Some(inside), (place == Place::Word).then_some(alone)];
    for address in forms
        .into_iter()
        .flatten()
        .flat_map(|form| form.captures_iter(text))
    {
        if let Some(password) = address.get(2) {
            let bytes = password.as_bytes();
            let port = bytes
                .iter()
                .take_while(|byte| byte.is_ascii_digit())
                .count();
            let is_port = port > 0 && matches!(bytes.get(port), Some(b'/' | b' ' | b'?'));
            if !is_port && value::classify(bytes, bytes.len()) != Class::Nothing {
                // An at sign after a slash can also be in the path.
                let slash = bytes.iter().position(|byte| *byte == b'/');
                let host = slash.and_then(|at| bytes[..at].iter().rposition(|byte| *byte == b'@'));
                let own = password.start()..password.start() + host.unwrap_or(bytes.len());
                add(b"", own, password.range(), ADDRESS, Hint::Clear);
            }
        }
    }
}

fn headers(
    text: &[u8],
    place: Place,
    add: &mut impl FnMut(&[u8], Range<usize>, Range<usize>, Kind, Hint),
) {
    static HEADER_FORM: OnceLock<Regex> = OnceLock::new();
    if !text
        .windows(HEADER_NAME.len())
        .any(|part| part.eq_ignore_ascii_case(HEADER_NAME))
    {
        return;
    }
    let form = HEADER_FORM.get_or_init(|| {
        pattern(
            r#"(?i)authorization["']?(?:\s*[:=]\s*["']?|\s*,\s*["'])(?:(?:basic|bearer|token|digest|apikey|negotiate|aws4-hmac-sha256|key|genie[a-z]*)[\s=:]+)?([^\s"',;]+(?:[^\s"']*[^\s"',;])?)"#,
        )
    });
    for header in form.captures_iter(text) {
        if let Some(secret) = header.get(1) {
            let is_scheme = [&b"basic"[..], b"bearer", b"token", b"digest"]
                .contains(&secret.as_bytes().to_ascii_lowercase().as_slice());
            if !is_scheme {
                let all = match place {
                    Place::Word | Place::Message => {
                        secret.start()..value_end(text, secret.range(), place)
                    }
                    Place::Command | Place::Code => secret.range(),
                };
                add(b"", secret.range(), all, HEADER, Hint::Clear);
            }
        }
    }
}

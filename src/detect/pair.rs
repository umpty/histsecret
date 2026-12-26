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
    /// The word of a command line, without its quotes.
    Word,
    /// Program code, where a value without quotes is the name of a variable.
    Code,
}

/// Whether a value beside such a name is certainly a secret, or possibly one, or
/// nothing.
fn judge(value: &[u8], literal: usize, hint: Hint) -> Option<bool> {
    const SHORTEST: usize = 4;
    let class = value::classify(value, literal);
    let is_certain = hint == Hint::Clear && class == Class::Strong;
    let is_possible = match hint {
        Hint::Clear => value.len() >= SHORTEST,
        Hint::Vague => value::is_random(value),
    };
    (class > Class::Nothing && (is_certain || is_possible)).then_some(is_certain)
}

/// A name and its value that are words of their own.
pub(super) fn assignment(name: &[u8], value: &Word, found: &mut Vec<Found>) {
    let all = 0..value.bytes.len();
    let Some(hint) = name::hint(name).filter(|_| !all.is_empty()) else {
        return;
    };
    if let Some(is_certain) = judge(&value.bytes, value.literal(&all), hint) {
        found.push(Found {
            place: value.typed(&all),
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
    if !text.iter().any(|byte| b":=,".contains(byte)) {
        return;
    }
    let mut add = |range: Range<usize>, kind, hint| {
        if range.is_empty() {
            return;
        }
        if let Some(is_certain) = judge(&text[range.clone()], literal(&range), hint) {
            found.push(Found {
                place: range,
                kind,
                is_certain,
            });
        }
    };
    addresses(text, &mut add);
    headers(text, &mut add);
    if place == Place::Word && whole(text, &mut add) {
        return;
    }
    let has_spaces = text.contains(&b' ');
    for pair in pairs().captures_iter(text) {
        let (Some(name), Some(value)) = (pair.get(1), pair.get(3)) else {
            continue;
        };
        let Some(hint) = name::hint(name.as_bytes()) else {
            continue;
        };
        let is_quoted = matches!(value.as_bytes().first(), Some(b'"' | b'\'')) && value.len() > 1;
        if is_quoted {
            add(value.start() + 1..value.end() - 1, NAMED, hint);
        } else if place == Place::Word {
            let range = value.start()..unquoted_end(text, value.end());
            let is_sentence =
                has_spaces && value::classify(&text[range.clone()], range.len()) < Class::Strong;
            if !is_sentence {
                add(range, NAMED, hint);
            }
        }
    }
}

/// `NAME=value` where the value is the whole rest of the word.
fn whole(word: &[u8], add: &mut impl FnMut(Range<usize>, Kind, Hint)) -> bool {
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
        Some(hint) => add(value, NAMED, hint),
        // `connection=user=me;password=...`
        None if pairs().is_match(&word[value]) => return false,
        None => {}
    }
    true
}

/// Up to the next space. What follows an ampersand or a comma can be the next
/// pair or the rest of the password, and nothing tells which.
fn unquoted_end(text: &[u8], end: usize) -> usize {
    text[end..]
        .iter()
        .position(u8::is_ascii_whitespace)
        .map_or(text.len(), |length| end + length)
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
/// can have one too.
fn addresses(text: &[u8], add: &mut impl FnMut(Range<usize>, Kind, Hint)) {
    static ADDRESS_FORM: OnceLock<Regex> = OnceLock::new();
    if crate::format::find(text, b"://").is_none() || !text.contains(&b'@') {
        return;
    }
    let form = ADDRESS_FORM
        .get_or_init(|| pattern(r#"[A-Za-z][A-Za-z0-9+.-]*://([^\s/:@"'<>]*):([^\s"'<>]+)@"#));
    for address in form.captures_iter(text) {
        if let Some(password) = address.get(2) {
            let is_port_and_path = password
                .as_bytes()
                .split(|byte| *byte == b'/')
                .next()
                .is_some_and(|port| !port.is_empty() && port.iter().all(u8::is_ascii_digit))
                && password.as_bytes().contains(&b'/');
            let class = value::classify(password.as_bytes(), password.len());
            if !is_port_and_path && class != Class::Nothing {
                add(password.range(), ADDRESS, Hint::Clear);
            }
        }
    }
}

fn headers(text: &[u8], add: &mut impl FnMut(Range<usize>, Kind, Hint)) {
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
                add(secret.range(), HEADER, Hint::Clear);
            }
        }
    }
}

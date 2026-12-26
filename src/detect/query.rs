//! Secrets in the commands of databases.

use std::sync::OnceLock;

use regex::bytes::Regex;

use super::value::{self, Class};
use super::{Found, Kind, pattern};

const SQL: Kind = Kind {
    id: "sql-password",
    title: "Password in SQL",
    replace: "the database server, with a new password for that user",
};
const REDIS: Kind = Kind {
    id: "redis-password",
    title: "Redis password",
    replace: "requirepass or the user list of the server",
};

pub(super) fn sql(text: &[u8], found: &mut Vec<Found>) {
    static FORMS: OnceLock<Regex> = OnceLock::new();
    let forms = FORMS.get_or_init(|| {
        let string = r"'((?:[^'\\]|''|\\.)*)'";
        pattern(&format!(
            r"(?i)\b(?:identified\s+(?:with\s+\S+\s+)?(?:by|as)(?:\s+password)?|(?:master_|source_|encrypted\s+|unencrypted\s+)?password\s*(?:for\s+\S+\s*)?[=(]?|(?:pragma\s+)?(?:re|hexre|hex)?key\s*=|attach\b.*\bkey\s|secret\s|crypt\s*\(|pgp_sym_(?:en|de)crypt\s*\([^,']*(?:'[^']*')?[^,']*,|aes_(?:en|de)crypt\s*\([^,']*(?:'[^']*')?[^,']*,)\s*{string}"
        ))
    });
    collect(forms, text, SQL, found);
    connection(text, found);
}

/// `host=db password=...`, which psql takes after `\connect` and in functions
/// that open another connection.
fn connection(text: &[u8], found: &mut Vec<Found>) {
    static FORM: OnceLock<Regex> = OnceLock::new();
    static OTHER: OnceLock<Regex> = OnceLock::new();
    let form = FORM.get_or_init(|| pattern(r#"(?i)\bpassword=([^\s'"$:?%@(][^\s'"]*)"#));
    let other = OTHER.get_or_init(|| pattern(r"(?i)\b(?:host|hostaddr|user|dbname|port)\s*=\s*\S"));
    if other.is_match(text) {
        collect(form, text, SQL, found);
    }
}

/// SQL in the word of a command line, which has to have a statement in it.
pub(super) fn quoted_sql(text: &[u8], found: &mut Vec<Found>) {
    static STATEMENT: OnceLock<Regex> = OnceLock::new();
    let statement = STATEMENT.get_or_init(|| {
        pattern(r"(?i)\b(?:alter|attach|change|create|grant|identified|insert|pragma|select|set|update)\s")
    });
    if statement.is_match(text) {
        sql(text, found);
    } else {
        connection(text, found);
    }
}

/// Whether the text asks a database, where a name with a value is a condition.
pub(super) fn is_question(text: &[u8]) -> bool {
    let start = text.trim_ascii_start();
    [&b"select "[..], b"delete ", b"explain "]
        .iter()
        .any(|verb| start.len() > verb.len() && start[..verb.len()].eq_ignore_ascii_case(verb))
}

pub(super) fn redis(text: &[u8], found: &mut Vec<Found>) {
    static FORMS: OnceLock<[Regex; 4]> = OnceLock::new();
    let forms = FORMS.get_or_init(|| {
        let word = r#""?([^\s"]+)"?"#;
        [
            pattern(&format!(r"(?i)^\s*auth\s+(?:\S+\s+)?{word}\s*$")),
            pattern(&format!(r"(?i)\b(?:requirepass|masterauth)\s+{word}")),
            pattern(&format!(r"(?i)\bauth2?\s+\S+\s+{word}\s*$")),
            pattern(r#"(?i)\bsetuser\b.*?\s"?>([^\s"]+)"#),
        ]
    });
    for form in forms {
        collect(form, text, REDIS, found);
    }
}

fn collect(form: &Regex, text: &[u8], kind: Kind, found: &mut Vec<Found>) {
    for place in form
        .captures_iter(text)
        .filter_map(|captures| captures.get(1))
    {
        let class = value::classify(place.as_bytes(), place.len());
        if class != Class::Nothing {
            let is_text = place.as_bytes().trim_ascii().len() < place.len();
            found.push(Found {
                place: place.range(),
                kind,
                is_certain: class > Class::Weak
                    && !is_text
                    && value::template(place.as_bytes()).is_none()
                    && !is_hash(place.as_bytes()),
            });
        }
    }
}

/// What a server stores instead of the password.
fn is_hash(value: &[u8]) -> bool {
    [
        &b"$2"[..],
        b"$1$",
        b"$5$",
        b"$6$",
        b"$y$",
        b"$argon2",
        b"SCRAM-SHA-256$",
        b"md5",
        b"*",
    ]
    .iter()
    .any(|start| value.starts_with(start) && value.len() > 30)
}

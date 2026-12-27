//! Whether a name, of a variable, a field or an option, says that its value is
//! a secret.

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Hint {
    /// Often a secret, and often something else.
    Vague,
    Clear,
}

const CLEAR: [&str; 21] = [
    "apikey",
    "apitoken",
    "authkey",
    "authtoken",
    "accesstoken",
    "bearer",
    "clientsecret",
    "jwt",
    "pass",
    "passcode",
    "passphrase",
    "passwd",
    "password",
    "passwort",
    "privatekey",
    "psk",
    "pwd",
    "secret",
    "secretkey",
    "token",
    "wachtwoord",
];

const VAGUE: [&str; 8] = [
    "auth",
    "authorization",
    "credential",
    "credentials",
    "key",
    "pin",
    "session",
    "sig",
];

/// Words before `key` that make it a secret one.
const KEY_KINDS: [&str; 13] = [
    "access",
    "account",
    "api",
    "app",
    "auth",
    "encryption",
    "license",
    "master",
    "private",
    "secret",
    "shared",
    "signing",
    "storage",
];

/// Last words of names that are about a secret and do not hold one.
const ABOUT: [&str; 93] = [
    "age",
    "audience",
    "backend",
    "bucket",
    "budget",
    "column",
    "days",
    "driver",
    "email",
    "engine",
    "form",
    "group",
    "hasher",
    "hashers",
    "issuer",
    "link",
    "namespace",
    "page",
    "param",
    "parameter",
    "realm",
    "region",
    "retries",
    "role",
    "rotation",
    "scope",
    "table",
    "username",
    "encryption",
    "env",
    "error",
    "help",
    "label",
    "message",
    "pattern",
    "range",
    "regex",
    "algorithm",
    "arn",
    "attempts",
    "bytes",
    "chars",
    "class",
    "command",
    "count",
    "cmd",
    "dir",
    "directory",
    "enabled",
    "endpoint",
    "exp",
    "expiration",
    "expires",
    "expiry",
    "field",
    "file",
    "filename",
    "format",
    "hash",
    "header",
    "hint",
    "id",
    "ids",
    "index",
    "key",
    "length",
    "level",
    "lifetime",
    "limit",
    "manager",
    "max",
    "min",
    "mode",
    "name",
    "names",
    "only",
    "path",
    "policy",
    "prefix",
    "prompt",
    "provider",
    "ref",
    "size",
    "source",
    "status",
    "store",
    "stdin",
    "timeout",
    "ttl",
    "type",
    "uri",
    "url",
    "version",
];

/// Words that say that the value is the name of something that exists.
const ABOUT_ANOTHER: [&str; 6] = ["existing", "hashed", "manage", "managed", "pull", "ref"];

/// Whether the name is that of a password, and not of a token or a key.
pub(super) fn is_password(name: &[u8]) -> bool {
    let words = [
        "pass",
        "passcode",
        "passphrase",
        "passwd",
        "password",
        "passwort",
        "pwd",
    ];
    parts(name)
        .last()
        .is_some_and(|last| words.contains(&last.as_str()))
}

pub(super) fn hint(name: &[u8]) -> Option<Hint> {
    // The directory of the shell. `Pwd` is a password in the settings of a
    // connection.
    if name == b"pwd" || name == b"PWD" {
        return None;
    }
    let parts = parts(name);
    let last = parts.last()?.as_str();
    let is_key =
        last == "key" && parts.len() > 1 && KEY_KINDS.contains(&parts[parts.len() - 2].as_str());
    if is_key {
        return Some(Hint::Clear);
    }
    if parts
        .iter()
        .any(|part| ABOUT_ANOTHER.contains(&part.as_str()))
    {
        return None;
    }
    if ABOUT.contains(&last) && last != "key" {
        return None;
    }
    let holds = |words: &[&str]| parts.iter().any(|part| words.contains(&part.as_str()));
    if last != "key" && holds(&CLEAR) {
        return Some(Hint::Clear);
    }
    let is_word = [
        "bypass",
        "compass",
        "encompass",
        "oldpwd",
        "overpass",
        "surpass",
        "trespass",
    ]
    .contains(&last);
    let is_joined = |ending: &str| last.len() > ending.len() && last.ends_with(ending) && !is_word;
    if [
        "accesskey",
        "apikey",
        "authkey",
        "pass",
        "passphrase",
        "passwd",
        "password",
        "pwd",
        "secret",
        "secretkey",
        "token",
    ]
    .into_iter()
    .any(is_joined)
    {
        return Some(Hint::Clear);
    }
    (VAGUE.contains(&last) || holds(&["secret", "password"])).then_some(Hint::Vague)
}

/// The words of a name in small letters: `dbPassword`, `DB_PASSWORD` and
/// `db-password` have the same.
fn parts(name: &[u8]) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut before = 0_u8;
    for (at, &byte) in name.iter().enumerate() {
        let next_is_small = name.get(at + 1).is_some_and(u8::is_ascii_lowercase);
        let starts_word = byte.is_ascii_uppercase()
            && (before.is_ascii_lowercase()
                || before.is_ascii_digit()
                || (before.is_ascii_uppercase() && next_is_small));
        if starts_word || !byte.is_ascii_alphanumeric() {
            parts.push(String::new());
        }
        if byte.is_ascii_alphanumeric()
            && let Some(part) = parts.last_mut()
        {
            part.push(char::from(byte.to_ascii_lowercase()));
        }
        before = byte;
    }
    parts.retain(|part| !part.is_empty());
    parts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_words_of_a_name() {
        for name in [
            "PASSWORD",
            "GHTOKEN",
            "SMTPPASS",
            "Pwd",
            "DB_PASSWORD",
            "dbPassword",
            "PGPASSWORD",
            "MYSQL_PWD",
            "github.token",
            "X-Api-Key",
            "PRIVATE-TOKEN",
            "AWS_SECRET_ACCESS_KEY",
            "AccountKey",
            "client_secret",
            "SECRET_KEY_BASE",
            "_authToken",
            "apikey",
            "ansible_become_pass",
            "APIKey",
            "RESTIC_PASSWORD",
        ] {
            assert_eq!(hint(name.as_bytes()), Some(Hint::Clear), "{name}");
        }
        for name in ["SSH_KEY", "sessionid_session", "auth", "pin"] {
            assert_eq!(hint(name.as_bytes()), Some(Hint::Vague), "{name}");
        }
        for name in [
            "PASSWORD_FILE",
            "token_type",
            "max_tokens",
            "existingSecret",
            "imagePullSecret",
            "OLDPWD",
            "compass",
            "passwordHash",
            "secretName",
            "bypass",
            "keyboard",
            "monkey",
            "compass",
            "HOME",
            "secret-id",
            "tokenizer",
            "PWD",
            "pwd",
            "",
            "--",
        ] {
            assert_eq!(hint(name.as_bytes()), None, "{name}");
        }
    }
}

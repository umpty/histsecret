//! What the value in the place of a secret looks like.

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Class {
    /// A variable, a placeholder of a manual, a file name or nothing at all.
    Nothing,
    /// A password that half the world uses on a test system.
    Weak,
    /// Could be a word or a name as well.
    Plain,
    /// Nobody would type this for another reason.
    Strong,
}

const WEAK: [&str; 50] = [
    "community",
    "public",
    "private",
    "123",
    "1234",
    "12345",
    "123456",
    "12345678",
    "123456789",
    "abc123",
    "admin",
    "admin123",
    "administrator",
    "bar",
    "changeit",
    "changeme",
    "default",
    "demo",
    "docker",
    "foo",
    "foobar",
    "guest",
    "hello",
    "letmein",
    "mariadb",
    "minioadmin",
    "mongo",
    "mypass",
    "mypassword",
    "mysql",
    "oracle",
    "pass",
    "pass123",
    "passw0rd",
    "password",
    "password1",
    "password123",
    "postgres",
    "qwerty",
    "rabbitmq",
    "redis",
    "root",
    "secret",
    "string",
    "swordfish",
    "test",
    "test123",
    "toor",
    "user",
    "vagrant",
];

const NOTHING: [&str; 24] = [
    "-",
    "ask",
    "disabled",
    "env",
    "false",
    "file",
    "keychain",
    "keyring",
    "nil",
    "no",
    "none",
    "null",
    "off",
    "on",
    "pass",
    "prompt",
    "required",
    "stdin",
    "true",
    "undefined",
    "value",
    "var",
    "x",
    "yes",
];

/// How manuals start the place of a secret.
const PLACEHOLDER: [&str; 6] = ["<your", "insert", "my-secret", "my_secret", "some_", "your"];

/// Parts of examples, that a careless password can have too.
const EXAMPLE: [&str; 8] = [
    "dummy",
    "example",
    "fake",
    "mysecret",
    "placeholder",
    "redacted",
    "replace",
    "sample",
];

/// The shortest rest beside a variable that is taken for a typed secret with a
/// dollar sign in it.
const SHORTEST_REST: usize = 4;

/// A password that says nothing when it is known.
pub(super) fn is_weak(value: &[u8]) -> bool {
    WEAK.iter()
        .any(|word| word.as_bytes().eq_ignore_ascii_case(value))
}

/// `literal` is the number of bytes that the shell does not replace.
pub(super) fn classify(value: &[u8], literal: usize) -> Class {
    if value.is_empty() || (literal < value.len() && literal < SHORTEST_REST) {
        return Class::Nothing;
    }
    let lower = value.to_ascii_lowercase();
    let is_one_of = |words: &[&str]| words.iter().any(|word| word.as_bytes() == lower);
    let is_placeholder = is_one_of(&NOTHING)
        || PLACEHOLDER
            .iter()
            .any(|start| lower.starts_with(start.as_bytes()))
        || lower == b"redacted"
        || is_one_byte_repeated(&lower)
        || is_variable_name(value)
        || is_ports(value)
        || is_mount(value)
        || is_lookup(value)
        || is_digest(value)
        || is_reference(value);
    if is_placeholder {
        return Class::Nothing;
    }
    let is_example = EXAMPLE
        .iter()
        .any(|part| crate::format::find(&lower, part.as_bytes()).is_some());
    if is_weak(value) || is_example {
        Class::Weak
    } else if is_random(value) {
        Class::Strong
    } else if is_path(value) {
        Class::Nothing
    } else if is_mixed(value) {
        Class::Strong
    } else if is_name_of_a_secret(&lower) {
        Class::Weak
    } else {
        Class::Plain
    }
}

/// `new_password` in the place of a value.
fn is_name_of_a_secret(lower: &[u8]) -> bool {
    [
        &b"password"[..],
        b"passphrase",
        b"secret",
        b"token",
        b"api_key",
        b"_key",
    ]
    .iter()
    .any(|part| crate::format::find(lower, part).is_some())
}

/// `<token>`, `{{ token }}`, `$token`, `%TOKEN%` and `[...]`, where the text
/// between the signs is a name.
fn is_reference(value: &[u8]) -> bool {
    const SIGNS: [(&[u8], &[u8]); 8] = [
        (b"<", b">"),
        (b"{", b"}"),
        (b"[", b"]"),
        (b"${", b"}"),
        (b"$(", b")"),
        (b"%", b"%"),
        (b"$", b""),
        (b"", b"..."),
    ];
    SIGNS.iter().any(|(start, end)| {
        value
            .strip_prefix(*start)
            .and_then(|rest| rest.strip_suffix(*end))
            .is_some_and(|name| {
                name.iter()
                    .all(|byte| byte.is_ascii_alphabetic() || b"_-. :|{}[]".contains(byte))
            })
    })
}

fn is_one_byte_repeated(value: &[u8]) -> bool {
    value.len() > 2 && value.iter().all(|byte| *byte == value[0])
}

/// `DB_PASSWORD` in the place of a value, as manuals write it.
fn is_variable_name(value: &[u8]) -> bool {
    value
        .iter()
        .all(|byte| byte.is_ascii_uppercase() || *byte == b'_')
        && ["PASS", "SECRET", "TOKEN", "KEY", "PWD"]
            .iter()
            .any(|part| crate::format::find(value, part.as_bytes()).is_some())
}

/// `path/to/disk2`, which a password with one slash is not taken for.
fn is_relative_path(value: &[u8]) -> bool {
    let is_name = |part: &[u8]| {
        part.first().is_some_and(u8::is_ascii_lowercase)
            && part.iter().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"_.-".contains(byte)
            })
    };
    value.split(|byte| *byte == b'/').count() > 2 && value.split(|byte| *byte == b'/').all(is_name)
}

/// `sha256:...`, which identifies something public.
fn is_digest(value: &[u8]) -> bool {
    [&b"sha1:"[..], b"sha256:", b"sha384:", b"sha512:"]
        .iter()
        .any(|start| value.starts_with(start))
}

fn is_path(value: &[u8]) -> bool {
    [
        &b"/"[..],
        b"./",
        b"../",
        b"~/",
        b"file:",
        b"http://",
        b"https://",
    ]
    .iter()
    .any(|start| value.starts_with(start))
        || [
            &b".pem"[..],
            b".key",
            b".json",
            b".txt",
            b".yml",
            b".yaml",
            b".env",
            b".crt",
        ]
        .iter()
        .any(|end| value.ends_with(end))
}

/// The name of something in a cluster, such as `app-db2`.
pub(super) fn is_resource(value: &[u8]) -> bool {
    value.contains(&b'-')
        && value.split(|byte| *byte == b'-').all(|part| {
            let letters = part
                .iter()
                .take_while(|byte| byte.is_ascii_lowercase())
                .count();
            !part.is_empty() && part.len() <= 16 && part[letters..].iter().all(u8::is_ascii_digit)
        })
}

/// `var.db_password` of terraform, and `db-password:latest`, a secret by the name
/// it has in a store.
fn is_lookup(value: &[u8]) -> bool {
    let is_name = |name: &[u8]| {
        name.iter()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_.-".contains(byte))
    };
    value.strip_suffix(b":latest").is_some_and(is_name)
        || [&b"var."[..], b"local.", b"data.", b"module.", b"env."]
            .iter()
            .any(|start| value.strip_prefix(*start).is_some_and(is_name))
}

/// `id=npm,src=.npmrc`, which tells docker where a secret is.
fn is_mount(value: &[u8]) -> bool {
    [&b"id="[..], b"source=", b"src=", b"type=", b"target="]
        .iter()
        .any(|start| value.starts_with(start))
}

/// `3306:3306`, the ports of a container.
fn is_ports(value: &[u8]) -> bool {
    value.contains(&b':')
        && value.split(|byte| *byte == b':').all(|part| {
            !part.is_empty()
                && part
                    .iter()
                    .all(|byte| byte.is_ascii_digit() || *byte == b'.')
        })
}

/// Long, without a structure that a person would read.
pub(super) fn is_random(value: &[u8]) -> bool {
    const SHORTEST: usize = 16;
    value.len() >= SHORTEST
        && value
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || b"+/=_-.~".contains(byte))
        && value.iter().any(u8::is_ascii_digit)
        && value.iter().any(u8::is_ascii_alphabetic)
        && is_varied(value)
        && changes(value) * 4 >= value.len()
        && !is_relative_path(value)
}

/// How often digits, small and capital letters follow each other.
fn changes(value: &[u8]) -> usize {
    let kind = |byte: &u8| match byte {
        b'0'..=b'9' => 0,
        b'a'..=b'z' => 1,
        b'A'..=b'Z' => 2,
        _ => 3,
    };
    value
        .windows(2)
        .filter(|pair| kind(&pair[0]) != kind(&pair[1]))
        .count()
}

/// Whether enough different characters are in it to be a token and not an
/// example such as `AAAA`.
pub(super) fn is_varied(value: &[u8]) -> bool {
    let mut seen = [false; 256];
    for byte in value {
        seen[usize::from(*byte)] = true;
    }
    seen.iter().filter(|is| **is).count() >= (value.len() / 3).clamp(4, 10)
}

/// Letters and digits in one part, small and capital letters without an order, or
/// signs that names do not have.
fn is_mixed(value: &[u8]) -> bool {
    if is_relative_path(value) {
        return false;
    }
    if value
        .iter()
        .any(|byte| !byte.is_ascii_alphanumeric() && !b"-_./:,= ".contains(byte))
    {
        return true;
    }
    value.split(|byte| b"-_./:,= ".contains(byte)).any(|part| {
        let has = |test: fn(&u8) -> bool| part.iter().any(test);
        let is_version =
            matches!(part, [b'v' | b'V', rest @ ..] if rest.iter().all(u8::is_ascii_digit));
        (has(u8::is_ascii_digit) && has(u8::is_ascii_alphabetic) && !is_version)
            || (has(u8::is_ascii_lowercase) && changes(part) * 2 >= part.len())
    })
}

/// Whether a word alone on a line is more likely a password, typed where the
/// program did not ask for one, than a command.
pub(super) fn is_lone_password(value: &[u8]) -> bool {
    const SHORTEST: usize = 8;
    const LONGEST: usize = 64;
    let has = |test: fn(&u8) -> bool| value.iter().any(test);
    let sign = |byte: &u8| b"!@#$%^&*?+".contains(byte);
    let is_usual = (SHORTEST..=LONGEST).contains(&value.len())
        && value.iter().all(u8::is_ascii_graphic)
        && value
            .first()
            .is_some_and(|byte| !b"-./~$!#%&*?(){}[]<>|;:\\\"'`=".contains(byte))
        && !value
            .iter()
            .any(|byte| b"/=(){}[]<>|;:\\\"'`,".contains(byte));
    let kinds = usize::from(has(u8::is_ascii_lowercase))
        + usize::from(has(u8::is_ascii_uppercase))
        + usize::from(has(u8::is_ascii_digit))
        + usize::from(has(sign));
    let is_address = value.split(|byte| *byte == b'@').count() == 2
        && value.contains(&b'.')
        && value
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || b"@._-".contains(byte));
    let is_file = value.contains(&b'.') && !has(sign);
    is_usual && !is_address && !is_file && kinds >= 3
}

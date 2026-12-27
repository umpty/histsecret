//! Secrets that are known by their place in the command line of a program.

mod places;
mod start;

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::OnceLock;

use super::name::{self, Hint};
use super::value::{self, Class};
use super::{Found, Kind};
use crate::words::{Command, Word};
use places::{LOGIN, OPTION, OPTIONS, PROGRAMS, Program, READERS, SESSION};

/// Options before an argument that take a value themselves.
const VALUED: [&str; 17] = [
    "-salt",
    "-in",
    "-m",
    "--method",
    "-S",
    "--salt",
    "-R",
    "--rounds",
    "-P",
    "-target-ip",
    "-hashes",
    "-aesKey",
    "-l",
    "-d",
    "--profile",
    "--region",
    "-dc-ip",
];

/// Where in a word the secret is.
#[derive(Clone, Copy)]
enum Part {
    All,
    After(u8),
    Source,
    /// All, unless it is `Name=value;Password=value`, where the names say it.
    Unnamed,
    /// The password in `user/password@server`, after the sign.
    Login(u8),
}

/// `patterns` has what `patterns` below says about each of the commands.
pub(super) fn find(commands: &[Command], patterns: &[Vec<bool>], found: &mut Vec<Found>) {
    for (at, command) in commands.iter().enumerate() {
        options(command, &patterns[at], found);
        settings(command, found);
        let starts = start::starts(&command.words);
        for start in &starts {
            program(&command.words, *start, found);
        }
        if let Some(last) = starts.last()
            && start::may_start(&command.words[*last])
        {
            let mut possible = Vec::new();
            for at in last + 1..command.words.len() {
                program(&command.words, at, &mut possible);
            }
            possible.retain(|secret| secret.is_certain);
            found.extend(possible.into_iter().map(|secret| Found {
                is_certain: false,
                ..secret
            }));
        }
        cookies(command, found);
        expect(commands, at, found);
        input(commands, at, found);
    }
}

fn program(words: &[Word], start: usize, found: &mut Vec<Found>) {
    for program in programs(base_name(&words[start].bytes)) {
        for place in program.places.split(' ') {
            look(place, &words[start + 1..], program, found);
        }
    }
}

/// Where a program stands that takes a command line as its arguments.
pub(super) fn shells(words: &[Word]) -> Option<usize> {
    start::starts(words).into_iter().find(|at| {
        let name = base_name(&words[*at].bytes);
        ["ssh", "eval", "watch", "mosh"]
            .iter()
            .any(|shell| shell.as_bytes() == name)
    })
}

/// Whether the words are a message for people.
pub(super) fn says(words: &[Word]) -> bool {
    words
        .first()
        .is_some_and(|word| is_one_of(base_name(&word.bytes), "logger notify-send wall say"))
}

/// Programs that take a pattern or a script, in which a name with a value is
/// what they look for or write.
const PATTERNS: &str = "grep egrep fgrep zgrep pcregrep ugrep rg ripgrep ag ack sed gsed ssed awk gawk mawk nawk perl jq yq jaq gron dasel xmlstarlet find fd locate mlocate plocate pgrep pkill tr cut expr test [ [[ look apropos highlight sd ast-grep semgrep history fc journalctl tshark tcpdump ngrep osascript jira string Select-String sls Where-Object findstr";
/// What git does with a pattern or a message.
const GIT: &str = "log grep show diff commit tag notes stash shortlog rev-list blame reflog";

/// Programs that take the text of a request or a release.
const TRACKERS: &str = "gh glab hub tea";
const TEXTS: &str = "pr mr issue issues release gist discussion repo workflow run search";
/// Options that take a pattern or a condition in every program.
const CONDITIONS: &str = "--grep --filter --filter-pattern --query --search --pattern --regexp --regex --match --include --exclude --jq --jsonpath --format --template --grep-invert --filter-expression --where";

fn takes_a_pattern(name: &[u8]) -> bool {
    static NAMES: OnceLock<HashSet<&[u8]>> = OnceLock::new();
    let names = NAMES.get_or_init(|| PATTERNS.split(' ').map(str::as_bytes).collect());
    names.contains(name)
}

/// For every word whether it belongs to a program or an option that takes a
/// pattern.
pub(super) fn patterns(words: &[Word]) -> Vec<bool> {
    let mut is_pattern = vec![false; words.len()];
    for start in start::starts(words) {
        let name = base_name(&words[start].bytes);
        let first = || {
            let is_verb = |word: &&Word| {
                word.bytes.first().is_some_and(u8::is_ascii_lowercase)
                    && !word.bytes.contains(&b'=')
            };
            words[start + 1..].iter().find(is_verb)
        };
        let is_one = takes_a_pattern(name)
            || (name == b"git" && first().is_some_and(|verb| is_one_of(&verb.bytes, GIT)))
            || (is_one_of(name, TRACKERS)
                && first().is_some_and(|verb| is_one_of(&verb.bytes, TEXTS)));
        is_pattern[start + 1..].fill(is_one);
    }
    for (at, word) in words.iter().enumerate() {
        if !word.bytes.starts_with(b"--") {
            continue;
        }
        let length = word.bytes.iter().position(|byte| *byte == b'=');
        if is_one_of(
            &word.bytes[..length.unwrap_or(word.bytes.len())],
            CONDITIONS,
        ) && let Some(own) = is_pattern.get_mut(at + usize::from(length.is_none()))
        {
            *own = true;
        }
    }
    is_pattern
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

const LITERAL: &[u8] = b"--from-literal=";
const COOKIE: &[u8] = b"cookie:";
/// Shorter values say which language or page somebody chose.
const SHORTEST_SESSION: usize = 16;

fn is_one_of(name: &[u8], names: &str) -> bool {
    names.split(' ').any(|known| known.as_bytes() == name)
}

fn base_name(word: &[u8]) -> &[u8] {
    let name = word.rsplit(|byte| *byte == b'/').next().unwrap_or(word);
    let name = match name.iter().position(|byte| *byte == b':') {
        Some(tag @ 1..) => &name[..tag],
        _ => name,
    };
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
            let other = other.trim_end_matches(['^', '=', ':', '%', ',', '~', '!', ';']);
            other.len() > 2 && word.starts_with(other.as_bytes())
        })
    };
    let (option, part, is_attached) = match place.as_bytes() {
        [.., b'^' | b'='] => (&place[..place.len() - 1], Part::All, true),
        [.., sign @ (b':' | b'%' | b',')] => (&place[..place.len() - 1], Part::After(*sign), false),
        [.., b'~'] => (&place[..place.len() - 1], Part::Source, false),
        [.., b';'] => (&place[..place.len() - 1], Part::Unnamed, false),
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
            let is_option = |word: &&Word| {
                word.bytes.starts_with(b"-")
                    && word.bytes.len() > 1
                    && word.bytes[1..]
                        .iter()
                        .all(|byte| byte.is_ascii_lowercase() || *byte == b'-')
            };
            if !is_attached && let Some(next) = words.next().filter(|word| !is_option(word)) {
                report(next, 0..next.bytes.len(), part, kind, found);
            }
        } else if let Some(rest) = word.bytes.strip_prefix(option.as_bytes()) {
            let start = option.len();
            if rest.starts_with(b"=") && !is_short {
                report(word, start + 1..word.bytes.len(), part, kind, found);
            } else if place.ends_with('^')
                || (is_short
                    && !place.ends_with('!')
                    && !is_other(&word.bytes)
                    && !word.bytes.starts_with(b"-password"))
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
    if let Some(rest) = number.strip_prefix('=') {
        for word in words {
            values(word, rest, kind, found);
        }
        return;
    }
    let (number, sign) = match number.as_bytes() {
        [.., sign @ (b'/' | b':' | b'!' | b'?')] => (&number[..number.len() - 1], *sign),
        _ => (number, 0),
    };
    let part = match sign {
        b'/' | b':' => Part::Login(sign),
        _ => Part::All,
    };
    let Ok(number) = number.parse::<usize>() else {
        return;
    };
    let is_argument = |at: &usize| {
        let has_value = |word: &Word| VALUED.iter().any(|option| option.as_bytes() == word.bytes);
        !words[*at].bytes.starts_with(b"-")
            && !at
                .checked_sub(1)
                .is_some_and(|before| has_value(&words[before]))
    };
    if let Some(at) = (0..words.len()).filter(is_argument).nth(number - 1) {
        let word = &words[at];
        let is_setting = name_of_setting(&word.bytes).is_some();
        if sign == b'!' && is_setting {
            return;
        }
        // The option before it can take it as its value, and there are too many to
        // know them.
        let is_after_option = at.checked_sub(1).is_some_and(|before| {
            let option = words[before].bytes.as_slice();
            option.starts_with(b"-") && !option.contains(&b'=') && !is_flag(option)
        });
        let mut own = Vec::new();
        report(word, 0..word.bytes.len(), part, kind, &mut own);
        let range = 0..word.bytes.len();
        let is_strong = || value::classify(&word.bytes, word.literal(&range)) == Class::Strong;
        if (is_after_option && !matches!(part, Part::Login(_))) || (sign == b'?' && !is_strong()) {
            for secret in &mut own {
                secret.is_certain = false;
            }
        }
        found.extend(own);
    }
}

/// `name` in `name=value`.
fn name_of_setting(word: &[u8]) -> Option<&[u8]> {
    let length = word.iter().position(|byte| *byte == b'=')?;
    let name = &word[..length];
    let is_name = |byte: &u8| byte.is_ascii_alphanumeric() || b"_-".contains(byte);
    (!name.is_empty() && name.iter().all(is_name)).then_some(name)
}

/// Where the value starts in `NAME=value`, or the start of anything else.
pub(super) fn assigned(word: &[u8]) -> usize {
    name_of_setting(word).map_or(0, |name| name.len() + 1)
}

/// Options of the programs with positions that stand alone, such as `-6` and
/// `-apr1` of openssl.
fn is_flag(option: &[u8]) -> bool {
    option[1..].iter().all(u8::is_ascii_digit)
        || [
            &b"-apr1"[..],
            b"--",
            b"-quiet",
            b"-table",
            b"-noverify",
            b"-reverse",
            b"-aixmd5",
            b"-no-print",
            b"-no-store",
            b"--raw",
        ]
        .contains(&option)
}

/// The value in `name=value`, or in kubectl in `--from-literal=name=value`. Only
/// one that looks like a secret or has the name of one is certain.
fn values(word: &Word, rest: &str, kind: Kind, found: &mut Vec<Found>) {
    let is_literal = word.bytes.starts_with(LITERAL);
    let is_other_option = word.bytes.starts_with(b"-") && !is_literal;
    if is_other_option || (rest == "literal" && !is_literal) {
        return;
    }
    let start = if is_literal { LITERAL.len() } else { 0 };
    let Some(length) = word.bytes[start..].iter().position(|byte| *byte == b'=') else {
        return;
    };
    let range = start + length + 1..word.bytes.len();
    let class = value::classify(&word.bytes[range.clone()], word.literal(&range));
    let class =
        value::template(&word.bytes[range.clone()]).map_or(class, |template| template.min(class));
    let is_named = name::hint(&word.bytes[start..start + length]) == Some(Hint::Clear);
    if class != Class::Nothing && !range.is_empty() {
        found.push(Found {
            place: word.typed(&range),
            kind,
            is_certain: rest != "?"
                && (class == Class::Strong || (is_named && class == Class::Plain)),
        });
    }
}

fn report(word: &Word, range: Range<usize>, part: Part, kind: Kind, found: &mut Vec<Found>) {
    if range.is_empty() {
        return;
    }
    let value = &word.bytes[range.clone()];
    let range = match part {
        Part::Unnamed if value.contains(&b'=') => return,
        Part::All | Part::Unnamed => range,
        Part::After(sign) => match value.iter().position(|byte| *byte == sign) {
            Some(at) => range.start + at + 1..range.end,
            None => return,
        },
        Part::Login(sign) => {
            let end = value
                .iter()
                .rposition(|byte| *byte == b'@')
                .unwrap_or(value.len());
            let is_name = |name: &[u8]| {
                !name.is_empty()
                    && name.iter().all(|byte| {
                        byte.is_ascii_alphanumeric()
                            || b"_$#\".-\\".contains(byte)
                            || (sign == b':' && *byte == b'/')
                    })
            };
            match value[..end].iter().position(|byte| *byte == sign) {
                Some(at) if is_name(&value[..at]) => range.start + at + 1..range.start + end,
                _ => return,
            }
        }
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
        for place in word.typed_parts(range) {
            found.push(Found {
                place,
                kind,
                is_certain: class > Class::Weak,
            });
        }
    }
}

/// `--password secret` and `--token=secret` of any program.
fn options(command: &Command, patterns: &[bool], found: &mut Vec<Found>) {
    let mut words = command
        .words
        .iter()
        .zip(patterns.iter().copied())
        .skip(1)
        .peekable();
    while let Some((word, is_pattern)) = words.next() {
        let Some((option, dashes)) = option(&word.bytes) else {
            continue;
        };
        let name_length = option
            .iter()
            .position(|byte| *byte == b'=')
            .unwrap_or(option.len());
        // It is the number of the key in `aws apigateway`.
        let is_number = &option[..name_length] == b"api-key" && command.words[0].bytes == b"aws";
        let is_known = !is_number
            && (name_length < option.len() || !is_flag_of(command, &word.bytes))
            && OPTIONS.iter().any(|known| {
                known
                    .as_bytes()
                    .eq_ignore_ascii_case(&option[..name_length])
            });
        if !is_known {
            continue;
        }
        let names_a_resource = option[..name_length].ends_with(b"secret");
        let (word, range) = if name_length < option.len() {
            (word, name_length + dashes + 1..word.bytes.len())
        } else {
            match words.peek() {
                Some((next, _)) if !next.bytes.starts_with(b"-") => (*next, 0..next.bytes.len()),
                _ => continue,
            }
        };
        if range.is_empty() {
            continue;
        }
        let value = &word.bytes[range.clone()];
        let class = value::classify(value, word.literal(&range));
        let class = value::template(value).map_or(class, |template| template.min(class));
        if class != Class::Nothing {
            let is_resource = names_a_resource && value::is_resource(value);
            let is_setting =
                name_of_setting(value).is_some_and(|name| name.len() + 1 < value.len());
            let is_certain = class == Class::Strong && !is_resource && !is_pattern && !is_setting;
            found.push(Found {
                place: word.typed(&range),
                kind: OPTION,
                is_certain,
            });
        }
    }
}

/// Whether the program asks for the password with that option, and what follows
/// is something else.
fn is_flag_of(command: &Command, option: &[u8]) -> bool {
    const ASKING: &str = "mysql mysqldump mysqladmin mysqlimport mysqlshow mysqlcheck mysqlslap mysqlbinlog mariadb mariadb-dump mariadb-admin mariadb-import mariadb-show mariadb-check mariadb-binlog psql pg_dump pg_dumpall pg_restore createdb dropdb createuser dropuser vacuumdb reindexdb clusterdb lpass systemd-cryptenroll php";
    option == b"--password"
        && start::starts(&command.words)
            .into_iter()
            .any(|at| is_one_of(base_name(&command.words[at].bytes), ASKING))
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
    let is_config = words[..=start]
        .iter()
        .any(|word| [&b"config"[..], b"configure"].contains(&word.bytes.as_slice()));
    for pair in words[start + 1..].windows(2) {
        let [name, value] = pair else { continue };
        let is_value = !value.bytes.is_empty()
            && !value.bytes.starts_with(b"-")
            && !name.bytes.contains(&b'=');
        if is_value && name::hint(&name.bytes) == Some(Hint::Clear) {
            let range = 0..value.bytes.len();
            let class = value::classify(&value.bytes, value.literal(&range));
            if class == Class::Strong {
                found.push(Found {
                    place: value.typed(&range),
                    kind: OPTION,
                    is_certain: is_config,
                });
            }
        }
    }
}

/// `echo secret | program` and `program <<< secret`.
fn input(commands: &[Command], at: usize, found: &mut Vec<Found>) {
    let command = &commands[at];
    let is_fed = at
        .checked_sub(1)
        .is_some_and(|before| commands[before].is_piped);
    if !is_fed && command.input.is_none() {
        return;
    }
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
    for before in commands[..at]
        .iter()
        .rev()
        .take_while(|before| before.is_piped)
    {
        let [program, .., last] = before.words.as_slice() else {
            continue;
        };
        match base_name(&program.bytes) {
            b"echo" | b"print" => {
                let end = last
                    .bytes
                    .strip_suffix(b"\\n")
                    .map_or(last.bytes.len(), <[u8]>::len);
                report(last, 0..end, part, kind, found);
            }
            b"printf" => {
                for text in printed(before) {
                    let mut from = 0;
                    for line in text.bytes.split(|byte| *byte == b'\n') {
                        report(&text, from..from + line.len(), part, kind, found);
                        from += line.len() + 1;
                    }
                }
            }
            _ => {}
        }
    }
}

/// What `printf` writes, as words that know where their parts were typed.
pub(super) fn printed(command: &Command) -> Vec<Word> {
    let words = &command.words;
    let is_printf = |word: &Word| base_name(&word.bytes) == b"printf";
    let Some(mut rest) = words.split_first().filter(|(name, _)| is_printf(name)) else {
        return Vec::new();
    };
    while let [option, after @ ..] = rest.1 {
        rest.1 = match option.bytes.as_slice() {
            b"--" => after,
            b"-v" => after.get(1..).unwrap_or_default(),
            _ => return option.printed(after),
        };
    }
    Vec::new()
}

/// `-b name=value` of curl and a `Cookie:` header, when the value is that of a
/// session.
fn cookies(command: &Command, found: &mut Vec<Found>) {
    let words = &command.words;
    let may_have_one = |word: &Word| {
        matches!(
            word.bytes[..],
            [b'-', b'b'] | [b'-', b'-', b'c', ..] | [b'C' | b'c', ..]
        )
    };
    if !words.iter().any(may_have_one) {
        return;
    }
    let is_curl = start::starts(words)
        .iter()
        .any(|at| base_name(&words[*at].bytes) == b"curl");
    for (at, word) in words.iter().enumerate() {
        let before = at
            .checked_sub(1)
            .map(|before| words[before].bytes.as_slice());
        let is_cookie = before == Some(b"--cookie") || (is_curl && before == Some(b"-b"));
        let start = if is_cookie {
            0
        } else if word.bytes.len() > COOKIE.len()
            && word.bytes[..COOKIE.len()].eq_ignore_ascii_case(COOKIE)
        {
            COOKIE.len()
        } else {
            continue;
        };
        let mut from = start;
        for part in word.bytes[start..].split_inclusive(|byte| *byte == b';') {
            let end = from + part.strip_suffix(b";").unwrap_or(part).len();
            let value = part
                .iter()
                .position(|byte| *byte == b'=')
                .map(|sign| from + sign + 1);
            from += part.len();
            let Some(range) = value.map(|value| value..end) else {
                continue;
            };
            let bytes = &word.bytes[range.clone()];
            let is_session = bytes.len() >= SHORTEST_SESSION
                && value::is_random(bytes)
                && value::classify(bytes, word.literal(&range)) == Class::Strong;
            if is_session {
                found.push(Found {
                    place: word.typed(&range),
                    kind: SESSION,
                    is_certain: true,
                });
            }
        }
    }
}

/// `send "secret"` in a script for expect, after it waited for a prompt.
fn expect(commands: &[Command], at: usize, found: &mut Vec<Found>) {
    let [send, .., last] = commands[at].words.as_slice() else {
        return;
    };
    let waits_for_password = at.checked_sub(1).is_some_and(|before| {
        let words = &commands[before].words;
        words.first().is_some_and(|word| word.bytes == b"expect")
            && words.iter().any(|word| {
                let text = word.bytes.to_ascii_lowercase();
                [&b"assword"[..], b"assphrase", b"pin"]
                    .iter()
                    .any(|part| crate::format::find(&text, part).is_some())
            })
    });
    if send.bytes == b"send" && waits_for_password {
        let end = [&b"\\r"[..], b"\\n"]
            .iter()
            .find_map(|end| last.bytes.strip_suffix(*end))
            .map_or(last.bytes.len(), <[u8]>::len);
        if value::template(&last.bytes[..end]).is_none() {
            report(last, 0..end, Part::All, LOGIN, found);
        }
    }
}

fn reads_secret(command: &Command) -> Option<Kind> {
    let words = &command.words;
    READERS.iter().find_map(|(names, options, kind)| {
        let at = start::starts(words)
            .into_iter()
            .find(|at| is_one_of(base_name(&words[*at].bytes), names))?;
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
                        let number = number.trim_end_matches(['/', ':', '!', '?']);
                        assert!(number.starts_with('=') || number.parse::<usize>().unwrap() > 0);
                    }
                    None => assert!(place.starts_with(['-', '/']), "{place}"),
                }
            }
        }
    }
}

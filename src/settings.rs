//! What the settings of a shell say about its history, read without running
//! them: assignments, the files that they read, and loops over files.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::bytes::{Regex, RegexBuilder};

/// Files that read each other could go on forever.
const DEEPEST: usize = 8;
const MOST_FILES: usize = 500;
/// A loop over files gives a variable several values.
const MOST_VALUES: usize = 200;
const LARGEST: u64 = 1 << 20;
/// No path is longer.
const LONGEST_WORD: usize = 8 << 10;
/// How many bytes are read in vain for the ends of quotes that have none.
const PATIENCE: usize = 4 << 20;
/// Directories of packages. What they bring does not choose a history.
const PACKAGES: [&str; 7] = [
    "/usr",
    "/opt",
    "/nix",
    "/snap",
    "/System",
    "/etc/profile.d",
    "/etc/zsh/zshrc.d",
];
/// Commands of which the output is run in the settings of many people, and that
/// say nothing about a history.
const HARMLESS: [&[u8]; 20] = [
    // The settings that Alpine brings with zsh.
    b"/etc/zsh/zshrc.d/",
    b"source \"$_plugin\"",
    b"histsecret guard",
    b"path_helper",
    b"brew shellenv",
    b"dircolors",
    b"lesspipe",
    b"ssh-agent",
    b"direnv hook",
    b"zoxide init",
    b"starship init",
    b"pyenv init",
    b"pyenv virtualenv-init",
    b"rbenv init",
    b"nodenv init",
    b"jenv init",
    b"fnm env",
    b"mise activate",
    b"completion",
    b"fzf --",
];

/// Whether a shell replaces its whole history file by what it remembers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rewrites {
    No,
    Yes,
    /// Its settings have lines that are not understood.
    Unknown,
}

type Values = Vec<Vec<u8>>;
type Get<'a> = &'a dyn Fn(&str) -> Option<OsString>;

/// A shell of which the settings are being read.
pub struct Settings<'a> {
    home: &'a Path,
    get: Get<'a>,
    variables: HashMap<Vec<u8>, Values>,
    files: BTreeSet<PathBuf>,
    depth: usize,
    pub histories: Vec<PathBuf>,
    /// Lines that name a history in a way that is not understood.
    pub unresolved: Vec<(PathBuf, usize)>,
    /// Lines that run or read something that is not looked at.
    pub skipped: BTreeMap<PathBuf, BTreeSet<usize>>,
    pub too_large: Vec<PathBuf>,
    has_rewriting_command: bool,
    /// `append_history` of zsh, and the options that do the same.
    adds: [bool; 4],
}

impl<'a> Settings<'a> {
    pub fn new(home: &'a Path, get: Get<'a>) -> Self {
        Self {
            home,
            get,
            variables: HashMap::new(),
            files: BTreeSet::new(),
            depth: 0,
            histories: Vec::new(),
            unresolved: Vec::new(),
            skipped: BTreeMap::new(),
            too_large: Vec::new(),
            has_rewriting_command: false,
            adds: [true, false, false, false],
        }
    }

    pub fn rewrites(&self) -> Rewrites {
        let is_prompt =
            (self.get)("PROMPT_COMMAND").is_some_and(|prompt| is_rewriting(prompt.as_bytes()));
        if self.has_rewriting_command || is_prompt || !self.adds.contains(&true) {
            Rewrites::Yes
        } else if self.skipped.is_empty() && self.too_large.is_empty() {
            Rewrites::No
        } else {
            Rewrites::Unknown
        }
    }

    /// Sets a variable that the shell has before it reads anything.
    #[must_use]
    pub fn with(mut self, name: &str, path: &Path) -> Self {
        let value = path.as_os_str().as_bytes().to_vec();
        self.variables.insert(name.into(), vec![value]);
        self
    }

    /// The paths that a variable can have, from the settings or else from the
    /// environment.
    pub fn paths(&self, name: &str) -> Vec<PathBuf> {
        let values = self.values(name.as_bytes()).unwrap_or_default();
        values
            .into_iter()
            .filter(|value| !value.is_empty())
            .map(|value| self.path(&value))
            .collect()
    }

    fn path(&self, value: &[u8]) -> PathBuf {
        match value.strip_prefix(b"~/") {
            Some(rest) => self.home.join(OsString::from_vec(rest.to_vec())),
            None => PathBuf::from(OsString::from_vec(value.to_vec())),
        }
    }

    fn values(&self, name: &[u8]) -> Option<Values> {
        if let Some(values) = self.variables.get(name) {
            return Some(values.clone());
        }
        let name = std::str::from_utf8(name).ok()?;
        let value = match name {
            "HOME" => self.home.as_os_str().as_bytes().to_vec(),
            "HOST" | "HOSTNAME" => rustix::system::uname().nodename().to_bytes().to_vec(),
            _ => (self.get)(name)?.into_vec(),
        };
        Some(vec![value])
    }

    pub fn read(&mut self, path: &Path) {
        let Some(details) = fs::metadata(path).ok().filter(fs::Metadata::is_file) else {
            return;
        };
        let real = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
        if !self.files.insert(real) {
            return;
        }
        if details.len() > LARGEST {
            self.too_large.push(path.to_owned());
            return;
        }
        let Ok(content) = fs::read(path) else { return };
        self.read_text(&content, path, 1);
    }

    fn read_text(&mut self, content: &[u8], path: &Path, first_line: usize) {
        self.depth += 1;
        let (mut line, mut at) = (first_line, 0);
        for command in commands(content) {
            let breaks = content[at..command.start].split(|byte| *byte == b'\n');
            line += breaks.count() - 1;
            at = command.start;
            self.run(&command.words, path, line);
        }
        self.depth -= 1;
    }

    fn skip(&mut self, words: &[&[u8]], file: &Path, line: usize) {
        let is_package = PACKAGES.iter().any(|directory| file.starts_with(directory));
        let text = words.join(&b" "[..]);
        let is_harmless = HARMLESS
            .iter()
            .any(|known| crate::format::find(&text, known).is_some());
        if !is_package && !is_harmless {
            self.skipped
                .entry(file.to_owned())
                .or_default()
                .insert(line);
        }
    }

    /// `setopt`, `unsetopt` and `set -o` of zsh, which ignores capitals and
    /// underscores in the names.
    fn option(&mut self, name: &[u8], is_on: bool) {
        const ADDING: [&[u8]; 4] = [
            b"appendhistory",
            b"sharehistory",
            b"incappendhistory",
            b"incappendhistorytime",
        ];
        let name: Vec<u8> = name
            .iter()
            .filter(|byte| **byte != b'_')
            .map(u8::to_ascii_lowercase)
            .collect();
        let (name, is_on) = match name.strip_prefix(b"no") {
            Some(name) => (name.to_vec(), !is_on),
            None => (name, is_on),
        };
        if let Some(at) = ADDING.iter().position(|known| *known == name) {
            self.adds[at] = is_on;
        }
    }

    fn run(&mut self, words: &[&[u8]], file: &Path, line: usize) {
        const BEFORE: [&[u8]; 11] = [
            b"then", b"do", b"else", b"elif", b"if", b"while", b"!", b"builtin", b"command", b"[[",
            b"{",
        ];
        let first = words.iter().position(|word| !BEFORE.contains(word));
        let words = &words[first.unwrap_or(words.len())..];
        if let [b"for", name, b"in", files @ ..] = words {
            let values = files.iter().filter_map(|word| self.value(word));
            let values: Values = values.flatten().take(MOST_VALUES).collect();
            self.variables.insert(name.to_vec(), values);
            return;
        }
        for word in words {
            match assignment(word) {
                Some((name, before, value)) => {
                    let value = self.value(value).and_then(|end| {
                        if !before {
                            return Some(end);
                        }
                        let start = self.values(name)?;
                        let all = |start: &Vec<u8>| {
                            let start = start.clone();
                            end.iter()
                                .map(move |end| [&start[..], end].concat())
                                .collect::<Vec<_>>()
                        };
                        let values: Values = start.iter().flat_map(all).take(MOST_VALUES).collect();
                        Some(values)
                            .filter(|values| values.iter().all(|value| value.len() <= LONGEST_WORD))
                    });
                    self.assign(name, value, file, line);
                }
                None => self.assign_unset(word, file, line),
            }
        }
        self.has_rewriting_command |= is_rewriting(&words.join(&b" "[..]));
        match words {
            [b"setopt", names @ ..] => names.iter().for_each(|name| self.option(name, true)),
            [b"unsetopt", names @ ..] => names.iter().for_each(|name| self.option(name, false)),
            [b"set", b"-o", name, ..] => self.option(name, true),
            [b"set", b"+o", name, ..] => self.option(name, false),
            [b"source" | b".", rest @ ..] => {
                let paths = rest.first().and_then(|name| self.value(name));
                let paths: Option<Vec<PathBuf>> =
                    paths.map(|paths| paths.iter().map(|path| self.path(path)).collect());
                let is_full = self.depth >= DEEPEST || self.files.len() >= MOST_FILES;
                match paths.filter(|paths| !is_full && paths.iter().all(|path| path.is_absolute()))
                {
                    Some(paths) => paths.iter().for_each(|path| self.read(path)),
                    None => self.skip(words, file, line),
                }
            }
            [b"eval", rest @ ..] => {
                let parts: Option<Vec<Vec<u8>>> = rest
                    .iter()
                    .map(|word| self.value(word)?.into_iter().next())
                    .collect();
                match parts.filter(|_| self.depth < DEEPEST) {
                    Some(parts) => self.read_text(&parts.join(&b' '), file, line),
                    None => self.skip(words, file, line),
                }
            }
            [b"printf", b"-v", b"HISTFILE", ..] => self.assign(b"HISTFILE", None, file, line),
            [b"printf", b"-v", name, ..] => {
                self.variables.remove(*name);
                self.skip(words, file, line);
            }
            _ => {}
        }
    }

    fn assign(&mut self, name: &[u8], values: Option<Values>, file: &Path, line: usize) {
        if name == b"HISTFILE" {
            let paths: Option<Vec<PathBuf>> = values.as_ref().map(|values| {
                let named = values.iter().filter(|value| !value.is_empty());
                let paths = named.map(|value| self.path(value));
                paths
                    .filter(|path| path != Path::new("/dev/null"))
                    .collect()
            });
            match paths.filter(|paths| paths.iter().all(|path| path.is_absolute())) {
                Some(paths) => self.histories.extend(paths),
                None => self.unresolved.push((file.to_owned(), line)),
            }
        }
        match values {
            Some(values) => self.variables.insert(name.to_vec(), values),
            None => self.variables.remove(name),
        };
    }

    /// `${NAME:=value}` and `${NAME=value}`. A history that is named so counts
    /// also when another one was named before, because not every condition around
    /// that one is understood.
    fn assign_unset(&mut self, word: &[u8], file: &Path, line: usize) {
        let mut at = 0;
        let word = &word[..word.len().min(LONGEST_WORD)];
        while let Some(start) = crate::format::find(&word[at..], b"${") {
            let start = at + start;
            let Some((name, sign, other)) = braces(&word[start..]) else {
                return;
            };
            let is_unset = || self.values(name).is_none_or(|values| values == [b""]);
            if sign.ends_with(b"=") && (name == b"HISTFILE" || is_unset()) {
                let value = self.value(other);
                self.assign(name, value, file, line);
            }
            at = start + 2;
        }
    }

    /// What a word can become, or nothing when that takes more than reading.
    fn value(&self, word: &[u8]) -> Option<Values> {
        if word.len() > LONGEST_WORD {
            return None;
        }
        let mut values: Values = vec![Vec::new()];
        let mut is_pattern = false;
        let mut quote = None;
        let mut at = 0;
        while at < word.len() {
            let byte = word[at];
            let mut part: Values = vec![vec![byte]];
            let mut length = 1;
            match (byte, quote) {
                (b'\'', None) => {
                    length = word[at + 1..].iter().position(|byte| *byte == b'\'')? + 2;
                    part = vec![word[at + 1..at + length - 1].to_vec()];
                }
                (b'"', _) => {
                    quote = if quote.is_none() { Some(b'"') } else { None };
                    part = vec![Vec::new()];
                }
                (b'\\', _) if at + 1 < word.len() => {
                    length = 2;
                    part = vec![vec![word[at + 1]]];
                    if word[at + 1] == b'\n' {
                        part = vec![Vec::new()];
                    }
                }
                (b'~', None) if values == [b""] && word.get(1).is_none_or(|byte| *byte == b'/') => {
                    part = self.values(b"HOME")?;
                }
                (b'$', _) => (part, length) = self.parameter(&word[at..])?,
                (b'`', _) | (b'(' | b')' | b'{' | b'}', None) => return None,
                (b'*' | b'?', None) => is_pattern = true,
                _ => {}
            }
            if let [end] = &part[..] {
                for value in &mut values {
                    value.extend(end);
                }
            } else {
                values = values
                    .iter()
                    .flat_map(|start| part.iter().map(move |end| [&start[..], end].concat()))
                    .take(MOST_VALUES)
                    .collect();
            }
            at += length;
            if values.iter().any(|value| value.len() > LONGEST_WORD) {
                return None;
            }
        }
        if is_pattern {
            values = values.iter().flat_map(|value| matching(value)).collect();
        }
        Some(values)
    }

    /// The values of `$NAME` or `${NAME...}` at the start of the text, and its
    /// length.
    fn parameter(&self, text: &[u8]) -> Option<(Values, usize)> {
        if text.get(1) != Some(&b'{') {
            let length = name_length(&text[1..]);
            let values = self.values(&text[1..=length])?;
            return (length > 0).then_some((values, length + 1));
        }
        let (name, sign, other) = braces(text)?;
        let length = name.len() + sign.len() + other.len() + 3;
        let known = self.values(name).filter(|values| {
            !sign.starts_with(b":") || values.iter().any(|value| !value.is_empty())
        });
        let values = match (sign, known) {
            (b"" | b"-" | b":-" | b"=" | b":=", Some(known)) => known,
            (b"-" | b":-" | b"=" | b":=", None) => self.value(other)?,
            _ => return None,
        };
        Some((values, length))
    }
}

/// The paths that fit an absolute pattern.
fn matching(pattern: &[u8]) -> Values {
    let mut found = vec![PathBuf::from("/")];
    for part in pattern
        .split(|byte| *byte == b'/')
        .filter(|part| !part.is_empty())
    {
        if !part.iter().any(|byte| b"*?".contains(byte)) {
            let part = std::ffi::OsStr::from_bytes(part);
            for path in &mut found {
                path.push(part);
            }
            continue;
        }
        found = found
            .iter()
            .flat_map(|directory| {
                let entries = fs::read_dir(directory).into_iter().flatten().flatten();
                let mut names: Vec<PathBuf> = entries
                    .filter(|entry| fits(entry.file_name().as_bytes(), part))
                    .map(|entry| entry.path())
                    .collect();
                names.sort();
                names
            })
            .take(MOST_VALUES)
            .collect();
    }
    found
        .into_iter()
        .map(|path| path.into_os_string().into_vec())
        .collect()
}

/// Whether a name fits a pattern with `*` and `?`.
fn fits(name: &[u8], pattern: &[u8]) -> bool {
    match (name, pattern) {
        ([b'.', ..], [b'*' | b'?', ..]) => false,
        _ => fits_rest(name, pattern),
    }
}

fn fits_rest(name: &[u8], pattern: &[u8]) -> bool {
    let (mut at, mut star) = ((0, 0), None);
    while at.0 < name.len() {
        match pattern.get(at.1) {
            Some(b'*') => {
                star = Some(at);
                at.1 += 1;
            }
            Some(byte) if *byte == b'?' || *byte == name[at.0] => at = (at.0 + 1, at.1 + 1),
            _ => {
                let Some(last) = &mut star else { return false };
                last.0 += 1;
                at = (last.0, last.1 + 1);
            }
        }
    }
    pattern[at.1..].iter().all(|byte| *byte == b'*')
}

fn name_length(text: &[u8]) -> usize {
    if text.first().is_some_and(u8::is_ascii_digit) {
        return 0;
    }
    let is_part = |byte: &&u8| byte.is_ascii_alphanumeric() || **byte == b'_';
    text.iter().take_while(is_part).count()
}

/// The name, whether the value comes after the one that it has, and the value.
fn assignment(word: &[u8]) -> Option<(&[u8], bool, &[u8])> {
    let length = name_length(word);
    let rest = &word[length..];
    let (is_added, value) = match rest.strip_prefix(b"+=") {
        Some(value) => (true, value),
        None => (false, rest.strip_prefix(b"=")?),
    };
    (length > 0).then_some((&word[..length], is_added, value))
}

/// Whether a command, or one in its quotes, writes the whole history file from
/// memory.
fn is_rewriting(text: &[u8]) -> bool {
    static FORM: OnceLock<Regex> = OnceLock::new();
    let form = FORM.get_or_init(|| {
        RegexBuilder::new(r"\b(?:history\s+-[a-z]*w|fc\s+-[A-Za-z]*W)")
            .unicode(false)
            .build()
            .expect("the pattern is a constant that a test uses")
    });
    form.is_match(text)
}

/// The parts of `${NAME`, a sign such as `:-`, and what follows up to `}`.
fn braces(text: &[u8]) -> Option<(&[u8], &[u8], &[u8])> {
    let end = end_of_braces(text)?;
    let inside = &text[2..end];
    let (name, rest) = inside.split_at(name_length(inside));
    let signs: [&[u8]; 7] = [b":-", b":=", b":+", b":?", b"-", b"=", b"+"];
    let sign = signs.iter().find(|sign| rest.starts_with(sign));
    let length = sign.map_or(0, |sign| sign.len());
    let (sign, other) = rest.split_at(length);
    (!name.is_empty() && (length > 0 || other.is_empty())).then_some((name, sign, other))
}

/// Where the `}` is that belongs to the `${` at the start.
fn end_of_braces(text: &[u8]) -> Option<usize> {
    let mut depth = 0;
    let mut at = 0;
    while at < text.len() {
        match text[at] {
            b'\\' => at += 1,
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => {}
        }
        at += 1;
    }
    None
}

struct Command<'a> {
    start: usize,
    words: Vec<&'a [u8]>,
}

/// The commands of a file, with their words as they are typed.
fn commands(content: &[u8]) -> Vec<Command<'_>> {
    let mut patience = PATIENCE;
    let mut commands = vec![Command {
        start: 0,
        words: Vec::new(),
    }];
    let mut at = 0;
    while at < content.len() {
        match content[at] {
            b' ' | b'\t' | b'\r' => at += 1,
            b'\\' if content.get(at + 1) == Some(&b'\n') => at += 2,
            b'\n' | b';' | b'&' | b'|' | b'(' | b')' | b'<' | b'>' => {
                at += 1;
                commands.push(Command {
                    start: at,
                    words: Vec::new(),
                });
            }
            b'#' => at += line_length(&content[at..]),
            _ => {
                let length = word_length(&content[at..], &mut patience);
                if let Some(command) = commands.last_mut() {
                    if command.words.is_empty() {
                        command.start = at;
                    }
                    command.words.push(&content[at..at + length]);
                }
                at += length;
            }
        }
    }
    commands.retain(|command| !command.words.is_empty());
    commands
}

fn line_length(text: &[u8]) -> usize {
    let is_other = |byte: &&u8| **byte != b'\n';
    text.iter().take_while(is_other).count()
}

/// The length of a word with its quotes, `$( )` and `${ }`. A quote that is
/// never closed ends with its line, and so does every word when there were many
/// of them.
fn word_length(text: &[u8], patience: &mut usize) -> usize {
    let mut open: Vec<u8> = Vec::new();
    let mut at = 0;
    let line = text;
    let text = &text[..text.len().min(*patience)];
    while at < text.len() {
        let byte = text[at];
        let last = open.last().copied();
        match (byte, last) {
            (b'\\', last) if last != Some(b'\'') => at += 1,
            (byte, Some(end)) if byte == end => {
                open.pop();
            }
            (_, Some(b'\'')) => {}
            (b'\'', last) if last != Some(b'"') => open.push(b'\''),
            (b'"' | b'`', _) => open.push(byte),
            (b'$', _) if text.get(at + 1) == Some(&b'(') => {
                open.push(b')');
                at += 1;
            }
            (b'$', _) if text.get(at + 1) == Some(&b'{') => {
                open.push(b'}');
                at += 1;
            }
            (byte, None) if byte.is_ascii_whitespace() || b";&|()<>".contains(&byte) => return at,
            _ => {}
        }
        at += 1;
    }
    if open.is_empty() && !text.is_empty() {
        text.len()
    } else {
        *patience -= text.len();
        line_length(line).max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn histories(files: &[(&str, &str)]) -> (Vec<String>, Vec<(String, usize)>) {
        let home = tempfile::TempDir::with_prefix("histsecret-test-").expect("a directory");
        for (name, content) in files {
            let path = home.path().join(name);
            fs::create_dir_all(path.parent().expect("a directory")).expect("it is made");
            fs::write(path, content).expect("it is written");
        }
        let get = |name: &str| (name == "SET").then(|| OsString::from("set"));
        let mut settings = Settings::new(home.path(), &get);
        settings.read(&home.path().join(files[0].0));
        let name = |path: &PathBuf| {
            let name = path.strip_prefix(home.path()).unwrap_or(path);
            name.display().to_string()
        };
        (
            settings.histories.iter().map(name).collect(),
            settings
                .unresolved
                .iter()
                .map(|(path, line)| (name(path), *line))
                .collect(),
        )
    }

    #[test]
    fn understands_how_people_set_a_history() {
        for (settings, expected) in [
            ("HISTFILE=~/a", "a"),
            ("export HISTFILE=$HOME/a;", "a"),
            ("[ -z x ] || export HISTFILE=\"$HOME\"/'a b'", "a b"),
            (": \"${HISTFILE:=$HOME/.${SET:-x}/a}\"", ".set/a"),
            (": ${HISTFILE=~/a}", "a"),
            ("HISTFILE=~/a; : ${HISTFILE:=~/b}", "a b"),
            ("HISTFILE=~/a; HISTFILE+=-$SET", "a a-set"),
            ("eval 'HISTFILE=~/a'", "a"),
            ("D=$HOME/d\nHISTFILE=${NONE:-${D}}/a", "d/a"),
            ("typeset -g HISTFILE=\\\n~/a", "a"),
            ("if [ 1 ]; then HISTFILE=~/a; fi", "a"),
            ("(( $+HISTFILE )) || HISTFILE=~/a\\ b", "a b"),
            ("echo \"it's\"; HISTFILE=~/a # HISTFILE=~/b", "a"),
            ("# it's\nHISTFILE=~/a", "a"),
            ("HISTFILE=/dev/null; HISTFILE=''", ""),
            ("MYHISTFILE=~/a; echo '; HISTFILE=~/a'", ""),
        ] {
            let (found, unresolved) = histories(&[("rc", settings)]);
            assert_eq!(
                (found.join(" ").as_str(), unresolved),
                (expected, vec![]),
                "{settings}"
            );
        }
    }

    #[test]
    fn says_which_line_it_does_not_understand() {
        for settings in [
            "HISTFILE=$(date)",
            "HISTFILE+=x",
            "printf -v HISTFILE %s x",
            "HISTFILE=$UNKNOWN/a",
            "HISTFILE=a",
            "HISTFILE=~/${a[1]}",
        ] {
            let (found, unresolved) = histories(&[("rc", &format!("a\\\nb\n{settings}\n"))]);
            assert_eq!(
                (found, unresolved),
                (vec![], vec![("rc".to_owned(), 3)]),
                "{settings}"
            );
        }
    }

    /// The settings in one file, with a home directory of its own.
    fn read<T>(content: &str, look: impl Fn(&Settings) -> T) -> T {
        let home = tempfile::TempDir::with_prefix("histsecret-test-").expect("a directory");
        let path = home.path().join("rc");
        fs::write(&path, content).expect("it is written");
        let get = |_: &str| None;
        let mut settings = Settings::new(home.path(), &get);
        settings.read(&path);
        look(&settings)
    }

    #[test]
    fn names_the_lines_that_it_skips() {
        for (content, expected) in [
            ("source \"$UNKNOWN/a\"", vec![1]),
            ("ls\nif [ 1 ]; then . a; fi\neval \"$(x init)\"", vec![2, 3]),
            ("source <(x completion zsh)", vec![1]),
            ("printf -v other '%s' x", vec![1]),
            (
                "eval \"$(histsecret guard bash)\"\neval \"$(dircolors -b)\"",
                vec![],
            ),
            ("eval 'HISTSIZE=1'; . ~/none; . /dev/null", vec![]),
        ] {
            let lines = read(content, |settings| {
                settings
                    .skipped
                    .values()
                    .flatten()
                    .copied()
                    .collect::<Vec<_>>()
            });
            assert_eq!(lines, expected, "{content}");
        }
    }

    #[test]
    fn knows_which_shells_write_everything() {
        for (content, expected) in [
            (
                "shopt -s histappend; PROMPT_COMMAND='history -a'",
                Rewrites::No,
            ),
            ("PROMPT_COMMAND=\"history -a; history -w\"", Rewrites::Yes),
            ("function bye { history -anw; }", Rewrites::Yes),
            ("trap 'fc -W' EXIT", Rewrites::Yes),
            ("unsetopt appendhistory", Rewrites::Yes),
            ("setopt NO_APPEND_HISTORY", Rewrites::Yes),
            ("set +o append_history", Rewrites::Yes),
            ("unsetopt appendhistory; setopt Share_History", Rewrites::No),
            ("setopt noappendhistory append_history", Rewrites::No),
            ("eval \"$(unknown)\"", Rewrites::Unknown),
            ("eval 'history -w'", Rewrites::Yes),
        ] {
            let rewrites = |settings: &Settings| settings.rewrites();
            assert_eq!(read(content, rewrites), expected, "{content}");
        }
    }

    #[test]
    fn reads_large_settings_quickly_and_no_larger_ones() {
        let start = std::time::Instant::now();
        for line in [
            "A=$HOME/b; ls\n",
            "echo don't\n",
            "x \"\\\n",
            "A+=${b:-\n",
            "$(\n",
        ] {
            let content = line.repeat((1 << 20) / line.len());
            let last = format!("{}\n\nHISTFILE=~/a", &content[..content.len() - 100]);
            let count = read(&last, |settings| settings.too_large.len());
            assert_eq!(count, 0);
        }
        assert!(start.elapsed().as_secs() < 30, "{:?}", start.elapsed());
        read(&"a\n".repeat(1 << 20), |settings| {
            assert_eq!(settings.too_large.len(), 1);
            assert_eq!(settings.rewrites(), Rewrites::Unknown);
        });
    }

    #[test]
    fn follows_the_files_that_the_settings_read() {
        let (found, _) = histories(&[
            (
                "rc",
                "source ~/one\n[ -r ~/two ] && . \"$HOME/two\"\nfor f in ~/d/*.sh; do\n  source \"$f\"\ndone\n. ~/rc\n. ~/none",
            ),
            ("one", "HISTFILE=~/h1; . ~/two"),
            ("two", "HISTFILE=~/h2; . ~/one"),
            ("d/a.sh", "HISTFILE=~/h3"),
            ("d/b.sh", "HISTFILE=~/h4"),
            ("d/.c.sh", "HISTFILE=~/h5"),
            ("d/c", "HISTFILE=~/h6"),
        ]);
        assert_eq!(found, ["h1", "h2", "h3", "h4"]);
    }

    #[test]
    fn a_name_fits_a_pattern() {
        for (name, pattern, expected) in [
            ("a.sh", "*.sh", true),
            ("a.sh", "?.sh", true),
            ("ab.sh", "?.sh", false),
            ("a.sh.sh", "*.sh", true),
            ("a.sh", "*.zsh", false),
            (".a", "*", false),
            ("1.2.21.3", "1*.2*.3", true),
        ] {
            assert_eq!(
                fits(name.as_bytes(), pattern.as_bytes()),
                expected,
                "{name} {pattern}"
            );
        }
    }

    proptest::proptest! {
        #[test]
        fn reads_any_file(content in "[a \"'\\\\$({})`=:\n;#]{0,60}") {
            let words = commands(content.as_bytes());
            for command in words {
                proptest::prop_assert!(!command.words.is_empty());
            }
            histories(&[("rc", &content)]);
        }
    }
}

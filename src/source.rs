//! Where the histories of a user are.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use regex::bytes::{Captures, Regex, RegexBuilder};

use crate::problem::{Note, Problem};
use crate::program::Program;
use crate::save;

type Variables = Box<dyn Fn(&str) -> Option<OsString>>;

/// The variables of the environment that say where a history is.
pub struct Environment {
    home: PathBuf,
    get: Variables,
}

/// A file that is or was the history of a program.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Source {
    pub program: Program,
    pub path: PathBuf,
    /// Whether it is a file beside a history, which no program writes to.
    pub is_copy: bool,
}

impl Source {
    fn new(program: Program, path: PathBuf) -> Self {
        Self {
            program,
            path,
            is_copy: false,
        }
    }
}

#[derive(Debug, Default)]
pub struct Sources {
    pub found: Vec<Source>,
    pub notes: Vec<Note>,
}

/// Files in the home directory that shells read before the first command, and
/// that can name another history.
const SETTINGS: [(&str, Program); 10] = [
    (".zshenv", Program::Zsh),
    (".zprofile", Program::Zsh),
    (".zshrc", Program::Zsh),
    (".zlogin", Program::Zsh),
    (".config/zsh/.zshrc", Program::Zsh),
    (".config/zsh/.zshenv", Program::Zsh),
    (".bashrc", Program::Bash),
    (".bash_profile", Program::Bash),
    (".bash_login", Program::Bash),
    (".profile", Program::Bash),
];

/// Files below the home directory. The first are what the programs use by
/// themselves, the others what people and frameworks choose often.
const USUAL: [(&str, Program); 23] = [
    (".bash_history", Program::Bash),
    (".local/state/bash/history", Program::Bash),
    (".zsh_history", Program::Zsh),
    (".zhistory", Program::Zsh),
    (".histfile", Program::Zsh),
    (".config/zsh/.zsh_history", Program::Zsh),
    (".config/zsh/.zhistory", Program::Zsh),
    (".local/state/zsh/history", Program::Zsh),
    (".local/share/zsh/history", Program::Zsh),
    (".cache/zsh/history", Program::Zsh),
    (".ash_history", Program::Ash),
    (".psql_history", Program::Psql),
    (".mysql_history", Program::Mysql),
    (".mariadb_history", Program::Mariadb),
    (".sqlite_history", Program::Sqlite),
    (".local/state/sqlite_history", Program::Sqlite),
    (".rediscli_history", Program::Redis),
    (".valkeycli_history", Program::Redis),
    (".python_history", Program::Python),
    (".node_repl_history", Program::Node),
    (".lesshst", Program::Less),
    (".local/state/lesshst", Program::Less),
    (".local/share/lesshst", Program::Less),
];

/// Variables that hold the path of a history.
const VARIABLES: [(&str, Program); 9] = [
    ("PSQL_HISTORY", Program::Psql),
    ("MYSQL_HISTFILE", Program::Mysql),
    ("MARIADB_HISTFILE", Program::Mariadb),
    ("SQLITE_HISTORY", Program::Sqlite),
    ("REDISCLI_HISTFILE", Program::Redis),
    ("VALKEYCLI_HISTFILE", Program::Redis),
    ("PYTHON_HISTORY", Program::Python),
    ("NODE_REPL_HISTORY", Program::Node),
    ("LESSHISTFILE", Program::Less),
];

/// Directories of the standard for them, and what is in them.
const DIRECTORIES: [(&str, &str, Program); 5] = [
    ("XDG_STATE_HOME", "lesshst", Program::Less),
    ("XDG_DATA_HOME", "lesshst", Program::Less),
    ("XDG_STATE_HOME", "sqlite_history", Program::Sqlite),
    ("XDG_STATE_HOME", "zsh/history", Program::Zsh),
    ("XDG_CACHE_HOME", "zsh/history", Program::Zsh),
];

const UNSUPPORTED: [(&str, &str); 14] = [
    (".local/share/atuin/history.db", "atuin"),
    (".config/nushell/history.sqlite3", "nushell"),
    (".config/nushell/history.txt", "nushell"),
    (
        "Library/Application Support/nushell/history.sqlite3",
        "nushell",
    ),
    ("Library/Application Support/nushell/history.txt", "nushell"),
    (".sh_history", "ksh"),
    (".history", "tcsh"),
    (".ipython/profile_default/history.sqlite", "ipython"),
    (".local/share/xonsh/history_json", "xonsh"),
    (".mongodb/mongosh/mongosh_repl_history", "mongosh"),
    (".mysqlsh/history.sql", "mysqlsh"),
    (".duckdb_history", "duckdb"),
    (".irb_history", "irb"),
    (".config/pgcli/history", "pgcli"),
];

impl Environment {
    pub fn new(get: impl Fn(&str) -> Option<OsString> + 'static) -> Result<Self, Problem> {
        let home = get("HOME")
            .filter(|home| !home.is_empty())
            .ok_or(Problem::NoHome)?;
        Ok(Self {
            home: PathBuf::from(home),
            get: Box::new(get),
        })
    }

    fn path(&self, name: &str) -> Option<PathBuf> {
        let value = (self.get)(name).filter(|value| !value.is_empty())?;
        Some(match value.as_bytes().strip_prefix(b"~/") {
            Some(rest) => self.home.join(OsString::from_vec(rest.to_vec())),
            None => PathBuf::from(value),
        })
    }

    fn directory(&self, name: &str, usual: &str) -> PathBuf {
        self.path(name).unwrap_or_else(|| self.home.join(usual))
    }
}

/// Every history that is there, also copies next to one, such as
/// `.bash_history.old`.
pub fn sources(environment: &Environment) -> Sources {
    let mut wanted = Vec::new();
    let mut notes = Vec::new();
    if let Some(path) = environment.path("HISTFILE") {
        let program = guess(&path, &beginning(&path)).unwrap_or(Program::Bash);
        wanted.push(Source::new(program, path));
    }
    settings(environment, &mut wanted, &mut notes);
    for (name, program) in VARIABLES {
        wanted.extend(
            environment
                .path(name)
                .map(|path| Source::new(program, path)),
        );
    }
    for (variable, name, program) in DIRECTORIES {
        wanted.extend(
            environment
                .path(variable)
                .map(|path| Source::new(program, path.join(name))),
        );
    }
    wanted.extend(
        USUAL
            .iter()
            .map(|(name, program)| Source::new(*program, environment.home.join(name))),
    );
    folders(environment, &mut wanted);

    let mut found = Vec::new();
    let mut seen = BTreeSet::new();
    let mut add = |source: Source| {
        let is_file = fs::metadata(&source.path).is_ok_and(|details| details.is_file());
        let real = fs::canonicalize(&source.path).ok().filter(|_| is_file);
        if real.is_none_or(|real| !seen.insert(real)) {
            return;
        }
        if is_packed(&source.path, b"") {
            notes.push(Note::Packed(source.path));
        } else {
            found.push(source);
        }
    };
    let copies: Vec<Source> = wanted.iter().flat_map(copies).collect();
    wanted.into_iter().chain(copies).for_each(&mut add);
    notes.extend(UNSUPPORTED.iter().filter_map(|(name, program)| {
        let path = environment.home.join(name);
        path.exists().then_some(Note::Unsupported { path, program })
    }));
    Sources { found, notes }
}

/// Histories of which there can be several in one directory.
fn folders(environment: &Environment, wanted: &mut Vec<Source>) {
    let data = environment.directory("XDG_DATA_HOME", ".local/share");
    let zsh = environment.directory("ZDOTDIR", "");
    wanted.push(Source::new(Program::Zsh, zsh.join(".zsh_history")));
    wanted.push(Source::new(Program::Zsh, zsh.join(".zhistory")));
    for (directory, ending, program) in [
        (data.join("fish"), "_history", Program::Fish),
        (
            data.join("powershell/PSReadLine"),
            "_history.txt",
            Program::PowerShell,
        ),
        (zsh.join(".zsh_sessions"), ".history", Program::Zsh),
        (zsh.join(".zsh_sessions"), ".historynew", Program::Zsh),
        (
            environment.home.join(".bash_sessions"),
            ".history",
            Program::Bash,
        ),
        (
            environment.home.join(".bash_sessions"),
            ".historynew",
            Program::Bash,
        ),
    ] {
        wanted.extend(
            names(&directory)
                .into_iter()
                .filter(|name| name.as_bytes().ends_with(ending.as_bytes()))
                .map(|name| Source::new(program, directory.join(name))),
        );
    }
}

fn names(directory: &Path) -> Vec<OsString> {
    let mut names: Vec<OsString> = fs::read_dir(directory)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.file_name())
        .collect();
    names.sort();
    names
}

/// Whether a file is compressed, encrypted or a database, by its name or its
/// first bytes. Nothing would be found in it, which would look like good news.
pub fn is_packed(path: &Path, content: &[u8]) -> bool {
    const ENDINGS: [&str; 9] = ["7z", "age", "asc", "bz2", "gpg", "gz", "xz", "zip", "zst"];
    const STARTS: [&[u8]; 10] = [
        b"\x1f\x8b",
        b"\x28\xb5\x2f\xfd",
        b"\xfd7zXZ",
        b"7z\xbc\xaf",
        b"BZh",
        b"PK\x03\x04",
        b"SQLite format 3\0",
        b"age-encryption.org",
        b"-----BEGIN PGP MESSAGE",
        b"\xff\xfe",
    ];
    STARTS.iter().any(|start| content.starts_with(start))
        || path
            .extension()
            .is_some_and(|ending| ENDINGS.iter().any(|packed| ending == *packed))
}

/// Files whose name starts with that of the history: backups, and what a shell
/// left behind that was killed while it was saving.
fn copies(source: &Source) -> Vec<Source> {
    let (Some(directory), Some(name)) = (source.path.parent(), source.path.file_name()) else {
        return Vec::new();
    };
    if name == "history" {
        return Vec::new();
    }
    names(directory)
        .into_iter()
        .filter(|other| {
            let other = other.as_bytes();
            other.len() > name.len()
                && other.starts_with(name.as_bytes())
                && !other.ends_with(save::UNFINISHED.as_bytes())
        })
        .map(|other| Source {
            // psql can keep one for each database, such as `.psql_history-shop`.
            is_copy: source.program != Program::Psql,
            ..Source::new(source.program, directory.join(other))
        })
        .collect()
}

/// `HISTFILE=...` in the settings of the shells, because that variable is
/// seldom passed on to other programs.
fn settings(environment: &Environment, wanted: &mut Vec<Source>, notes: &mut Vec<Note>) {
    static FORM: OnceLock<Regex> = OnceLock::new();
    let form = FORM.get_or_init(|| {
        RegexBuilder::new(r#"^(?:[^#]*[\s;&])?HISTFILE=(?:"([^"]*)"|'([^']*)'|([^\s;&|#]*))"#)
            .unicode(false)
            .build()
            .expect("the pattern is a constant that a test uses")
    });
    let directory = environment.path("ZDOTDIR");
    let more = directory.iter().flat_map(|directory| {
        [".zshenv", ".zshrc"].map(|name| (directory.join(name), Program::Zsh))
    });
    let usual = SETTINGS.map(|(name, program)| (environment.home.join(name), program));
    for (path, program) in usual.into_iter().chain(more) {
        let Ok(content) = fs::read(&path) else {
            continue;
        };
        for (number, line) in content.split(|byte| *byte == b'\n').enumerate() {
            let Some(value) = form
                .captures(line)
                .and_then(|parts| parts.get(1).or(parts.get(2)).or(parts.get(3)))
            else {
                continue;
            };
            if value.is_empty() || value.as_bytes() == b"/dev/null" {
                continue;
            }
            match expand(value.as_bytes(), environment) {
                Some(path) => wanted.push(Source::new(program, path)),
                None => notes.push(Note::Unresolved {
                    path: path.clone(),
                    line: number + 1,
                }),
            }
        }
    }
}

/// Fills in `~`, `$NAME`, `${NAME}` and `${NAME:-other}`. Nothing else is
/// understood.
fn expand(value: &[u8], environment: &Environment) -> Option<PathBuf> {
    static FORM: OnceLock<Regex> = OnceLock::new();
    let form = FORM.get_or_init(|| {
        RegexBuilder::new(r"\$(?:([A-Za-z_]\w*)|\{([A-Za-z_]\w*)(?::?-([^{}]*))?\})")
            .unicode(false)
            .build()
            .expect("the pattern is a constant that a test uses")
    });
    let mut path = value.to_vec();
    for _ in 0..4 {
        let mut is_known = true;
        path = form
            .replace_all(&path, |parts: &Captures| {
                let name = parts
                    .get(1)
                    .or(parts.get(2))
                    .map_or(&b""[..], |name| name.as_bytes());
                let name = std::str::from_utf8(name).unwrap_or_default();
                let known = match name {
                    "HOME" => Some(environment.home.clone()),
                    "ZDOTDIR" => Some(environment.directory("ZDOTDIR", "")),
                    "XDG_STATE_HOME" | "XDG_DATA_HOME" | "XDG_CACHE_HOME" | "XDG_CONFIG_HOME" => {
                        environment.path(name)
                    }
                    _ => None,
                };
                match (known, parts.get(3)) {
                    (Some(path), _) => path.into_os_string().into_vec(),
                    (None, Some(other)) => other.as_bytes().to_vec(),
                    (None, None) => {
                        is_known = false;
                        Vec::new()
                    }
                }
            })
            .into_owned();
        if !is_known {
            return None;
        }
    }
    if path.iter().any(|byte| b"$`*?(){}".contains(byte)) {
        return None;
    }
    let path = match path.strip_prefix(b"~/") {
        Some(rest) => environment.home.join(OsString::from_vec(rest.to_vec())),
        None => PathBuf::from(OsString::from_vec(path)),
    };
    path.is_absolute().then_some(path)
}

fn beginning(path: &Path) -> Vec<u8> {
    crate::history::read(path).unwrap_or_default()
}

/// Which program wrote a file, by its name or else by its content.
pub fn guess(path: &Path, content: &[u8]) -> Option<Program> {
    let name = path.file_name()?.as_bytes().to_ascii_lowercase();
    let is_named = |part: &str| crate::format::find(&name, part.as_bytes()).is_some();
    let by_name = [
        ("zsh", Program::Zsh),
        (".zhistory", Program::Zsh),
        ("bash", Program::Bash),
        ("fish", Program::Fish),
        ("consolehost", Program::PowerShell),
        ("psql", Program::Psql),
        ("mysql", Program::Mysql),
        ("mariadb", Program::Mariadb),
        ("sqlite", Program::Sqlite),
        ("rediscli", Program::Redis),
        ("valkeycli", Program::Redis),
        ("python", Program::Python),
        ("node_repl", Program::Node),
        ("lesshst", Program::Less),
        ("ash_history", Program::Ash),
    ];
    if let Some((_, program)) = by_name.iter().find(|(part, _)| is_named(part)) {
        return Some(*program);
    }
    let first = content.split(|byte| *byte == b'\n').next()?;
    let digits = |bytes: &[u8]| bytes.first().is_some_and(u8::is_ascii_digit);
    if first.starts_with(b"- cmd:") {
        Some(Program::Fish)
    } else if first.starts_with(b".less-history-file:") {
        Some(Program::Less)
    } else if first.strip_prefix(b": ").is_some_and(digits) {
        Some(Program::Zsh)
    } else if first.strip_prefix(b"#").is_some_and(digits) {
        Some(Program::Bash)
    } else {
        None
    }
}

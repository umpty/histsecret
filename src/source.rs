//! Where the histories of a user are.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use crate::problem::{Note, Problem};
use crate::program::Program;
use crate::save;
use crate::settings::{Rewrites, Settings};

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
    /// What the settings of the shells say about it.
    pub rewrites: Vec<(Program, Rewrites)>,
}

/// What shells read before the first command. A name that does not start with /
/// is in the home directory, and for zsh in `ZDOTDIR`.
const BASH: [&str; 7] = [
    "/etc/profile",
    ".bash_profile",
    ".bash_login",
    ".profile",
    "/etc/bash.bashrc",
    "/etc/bashrc",
    ".bashrc",
];
/// The first can say where the others are.
const ZSH_FIRST: [&str; 3] = ["/etc/zshenv", "/etc/zsh/zshenv", ".zshenv"];
const ZSH_SYSTEM: [&str; 6] = [
    "/etc/zprofile",
    "/etc/zsh/zprofile",
    "/etc/zshrc",
    "/etc/zsh/zshrc",
    "/etc/zlogin",
    "/etc/zsh/zlogin",
];
const ZSH: [&str; 4] = [".zshenv", ".zprofile", ".zshrc", ".zlogin"];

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

/// Below the directory of a variable, or below the home directory.
const UNSUPPORTED: [(&str, &str, &str); 14] = [
    ("XDG_DATA_HOME", "atuin/history.db", "atuin"),
    ("XDG_CONFIG_HOME", "nushell/history.sqlite3", "nushell"),
    ("XDG_CONFIG_HOME", "nushell/history.txt", "nushell"),
    (
        "",
        "Library/Application Support/nushell/history.sqlite3",
        "nushell",
    ),
    (
        "",
        "Library/Application Support/nushell/history.txt",
        "nushell",
    ),
    ("", ".sh_history", "ksh"),
    ("", ".history", "tcsh"),
    ("", ".ipython/profile_default/history.sqlite", "ipython"),
    ("XDG_DATA_HOME", "xonsh/history_json", "xonsh"),
    ("", ".mongodb/mongosh/mongosh_repl_history", "mongosh"),
    ("", ".mysqlsh/history.sql", "mysqlsh"),
    ("", ".duckdb_history", "duckdb"),
    ("", ".irb_history", "irb"),
    ("XDG_CONFIG_HOME", "pgcli/history", "pgcli"),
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
}

fn notes_about(settings: &Settings) -> Vec<Note> {
    let unresolved = settings.unresolved.iter().cloned();
    let skipped = settings.skipped.iter().map(|(path, lines)| Note::Skipped {
        path: path.clone(),
        lines: lines.iter().copied().collect(),
    });
    let too_large = settings.too_large.iter().cloned();
    unresolved
        .map(|(path, line)| Note::Unresolved { path, line })
        .chain(skipped)
        .chain(too_large.map(Note::LargeSettings))
        .collect()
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
    let shells = settings(environment);
    for (program, settings) in &shells {
        let histories = settings.histories.iter().cloned();
        wanted.extend(histories.map(|path| Source::new(*program, path)));
        for note in notes_about(settings) {
            // Both shells can read the same file.
            if !notes.contains(&note) {
                notes.push(note);
            }
        }
    }
    // A shell passes on what its settings set, and it is not always the shell
    // that started this program.
    let paths = |name: &str| {
        let of_shells = shells.iter().flat_map(|(_, settings)| settings.paths(name));
        let mut paths: Vec<PathBuf> = environment
            .path(name)
            .into_iter()
            .chain(of_shells)
            .collect();
        paths.sort();
        paths.dedup();
        paths
    };
    let directories = |name: &str, usual: &str| {
        let mut directories = paths(name);
        directories.push(environment.home.join(usual));
        directories
    };
    for (name, program) in VARIABLES {
        wanted.extend(
            paths(name)
                .into_iter()
                .map(|path| Source::new(program, path)),
        );
    }
    for (variable, name, program) in DIRECTORIES {
        let directories = paths(variable).into_iter();
        wanted.extend(directories.map(|path| Source::new(program, path.join(name))));
    }
    wanted.extend(
        USUAL
            .iter()
            .map(|(name, program)| Source::new(*program, environment.home.join(name))),
    );
    for data in directories("XDG_DATA_HOME", ".local/share") {
        folders(&of_data(&data), &mut wanted);
    }
    for zsh in directories("ZDOTDIR", "") {
        wanted.push(Source::new(Program::Zsh, zsh.join(".zsh_history")));
        wanted.push(Source::new(Program::Zsh, zsh.join(".zhistory")));
        folders(
            &of_sessions(zsh.join(".zsh_sessions"), Program::Zsh),
            &mut wanted,
        );
    }
    folders(
        &of_sessions(environment.home.join(".bash_sessions"), Program::Bash),
        &mut wanted,
    );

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
    for (base, name, program) in UNSUPPORTED {
        let bases = match base {
            "XDG_DATA_HOME" => directories(base, ".local/share"),
            "XDG_CONFIG_HOME" => directories(base, ".config"),
            _ => vec![environment.home.clone()],
        };
        let there = bases
            .into_iter()
            .map(|base| base.join(name))
            .filter(|path| path.exists());
        notes.extend(there.map(|path| Note::Unsupported { path, program }));
    }
    let rewrites = shells
        .iter()
        .map(|(program, settings)| (*program, settings.rewrites()))
        .collect();
    Sources {
        found,
        notes,
        rewrites,
    }
}

/// A directory with several histories, and how their names end.
type Folder = (PathBuf, &'static str, Program);

fn of_data(data: &Path) -> [Folder; 2] {
    [
        (data.join("fish"), "_history", Program::Fish),
        (
            data.join("powershell/PSReadLine"),
            "_history.txt",
            Program::PowerShell,
        ),
    ]
}

/// macOS keeps one for each window of the terminal.
fn of_sessions(directory: PathBuf, program: Program) -> [Folder; 2] {
    [
        (directory.clone(), ".history", program),
        (directory, ".historynew", program),
    ]
}

fn folders(folders: &[Folder], wanted: &mut Vec<Source>) {
    for (directory, ending, program) in folders {
        wanted.extend(
            names(directory)
                .into_iter()
                .filter(|name| name.as_bytes().ends_with(ending.as_bytes()))
                .map(|name| Source::new(*program, directory.join(name))),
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

/// Reads the settings of bash and zsh, because `HISTFILE` is seldom passed on
/// to other programs.
fn settings(environment: &Environment) -> [(Program, Settings<'_>); 2] {
    let home = &environment.home;
    let new = || Settings::new(home, &*environment.get);
    let mut bash = new().with("HISTFILE", &home.join(".bash_history"));
    for name in BASH {
        bash.read(&home.join(name));
    }
    let mut zsh = new();
    for name in ZSH_FIRST.iter().chain(&ZSH_SYSTEM) {
        zsh.read(&home.join(name));
    }
    let mut directories = zsh.paths("ZDOTDIR");
    directories.extend([home.clone(), home.join(".config/zsh")]);
    for directory in directories {
        for name in ZSH {
            zsh.read(&directory.join(name));
        }
    }
    [(Program::Bash, bash), (Program::Zsh, zsh)]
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

//! Reads the histories that a command is about.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::{FOUND, Failure, Selection, UNFINISHED, complain};
use crate::history::{self, History};
use crate::open;
use crate::problem::{Note, Problem, escape};
use crate::program::Program;
use crate::settings::Rewrites;
use crate::source::{self, Environment, Source, Sources};

/// The histories that were read, and whether that worked for all of them.
pub(super) struct Loaded {
    pub(super) histories: Vec<History>,
    pub(super) is_complete: bool,
    /// The real paths of those that a program can be writing now.
    pub(super) live: BTreeSet<PathBuf>,
    /// Which shells replace their whole history when they save it.
    rewrites: Vec<(Program, Rewrites)>,
}

impl Loaded {
    /// Whether an open program writes back what was removed.
    pub(super) fn rewrites(&self, program: Program) -> Rewrites {
        if program.writes_back() {
            return Rewrites::Yes;
        }
        let of_shell = self.rewrites.iter().find(|(shell, _)| *shell == program);
        of_shell.map_or(Rewrites::No, |(_, rewrites)| *rewrites)
    }

    pub(super) fn code(&self, is_done: bool) -> u8 {
        match (is_done, self.is_complete) {
            (_, false) => UNFINISHED,
            (true, true) => 0,
            (false, true) => FOUND,
        }
    }
}

pub(super) fn load(selection: &Selection) -> Result<Loaded, Failure> {
    let environment = Environment::new(|name| std::env::var_os(name));
    let mut notes = Vec::new();
    let mut live;
    let rewrites;
    let results: Vec<_> = if selection.files.is_empty() {
        let sources = source::sources(&environment?);
        notes = sources.notes;
        live = sources.found;
        rewrites = sources.rewrites;
        live.iter()
            .map(|source| named(&source.path, Some(source.program)))
            .collect()
    } else {
        let sources = environment.map_or_else(
            |_| Sources::default(),
            |environment| source::sources(&environment),
        );
        live = sources.found;
        rewrites = sources.rewrites;
        let wanted: BTreeSet<PathBuf> = selection
            .files
            .iter()
            .filter_map(|path| fs::canonicalize(path).ok())
            .collect();
        live.retain(|source| {
            fs::canonicalize(&source.path).is_ok_and(|path| wanted.contains(&path))
        });
        let files = selection.files.iter();
        files.map(|path| named(path, selection.program)).collect()
    };
    live.retain(|source| !source.is_copy);
    notes.extend(unsaved(&live, &open::open_programs()));
    let is_detail = |note: &Note| matches!(note, Note::Skipped { .. });
    for note in &notes {
        if !(selection.quiet && is_detail(note)) {
            complain(note);
        }
    }
    let is_unresolved =
        |note: &Note| matches!(note, Note::Unresolved { .. } | Note::LargeSettings(_));
    let mut loaded = Loaded {
        histories: Vec::new(),
        is_complete: !notes.iter().any(is_unresolved),
        live: live
            .iter()
            .filter_map(|source| fs::canonicalize(&source.path).ok())
            .collect(),
        rewrites,
    };
    for result in results {
        match result {
            Ok(history) => loaded.histories.push(history),
            Err(problem) => {
                complain(&problem);
                loaded.is_complete = false;
            }
        }
    }
    if loaded.is_complete && loaded.histories.is_empty() {
        return Err(Problem::NoHistory.into());
    }
    if !selection.quiet && !loaded.histories.is_empty() {
        let paths = loaded.histories.iter().map(|history| escape(&history.path));
        let paths: Vec<String> = paths.collect();
        complain(&format!("read {}", paths.join(", ")));
    }
    Ok(loaded)
}

/// A file that was given on the command line.
fn named(path: &Path, program: Option<Program>) -> Result<History, Problem> {
    let (path, content) = if path.as_os_str() == "-" {
        let path = PathBuf::from("standard input");
        let content = history::read_all(io::stdin(), &path)?;
        (path, content)
    } else {
        (path.to_owned(), history::read(path)?)
    };
    if source::is_packed(&path, &content) {
        return Err(Problem::Packed(path));
    }
    let program = program
        .or_else(|| source::guess(&path, &content))
        .ok_or_else(|| Problem::UnknownProgram(path.clone()))?;
    Ok(History::new(path, program, content))
}

/// Programs that write their history when they close.
fn unsaved(sources: &[Source], open: &[Program]) -> Vec<Note> {
    [
        Program::Bash,
        Program::Zsh,
        Program::Python,
        Program::Psql,
        Program::Mysql,
        Program::Mariadb,
        Program::Sqlite,
        Program::Less,
    ]
    .into_iter()
    .filter(|program| sources.iter().any(|source| source.program == *program))
    .filter_map(|program| {
        let count = open.iter().filter(|open| **open == program).count();
        (count > 0).then_some(Note::Unsaved { program, count })
    })
    .collect()
}

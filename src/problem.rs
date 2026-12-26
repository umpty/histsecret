//! What can go wrong with one history, and what the user should know about.

use std::fmt::{Display, Write as _};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use crate::program::Program;
use crate::save::Refusal;

/// Why a history could not be read or changed.
#[derive(Debug, thiserror::Error)]
pub enum Problem {
    #[error("HOME is not set, so the histories cannot be found. Name the files")]
    NoHome,
    #[error("found no history to read, so nothing was checked. Name the files")]
    NoHistory,
    #[error("cannot read {}: {source}", escape(.path))]
    Read { path: PathBuf, source: io::Error },
    #[error("cannot read {}: it is not a file", escape(.0))]
    NotAFile(PathBuf),
    #[error("cannot read {}: it is larger than {} MiB", escape(.0), crate::history::LARGEST >> 20)]
    TooLarge(PathBuf),
    #[error("cannot read {}: it is compressed, encrypted or a database", escape(.0))]
    Packed(PathBuf),
    #[error("cannot change {}: {source}", escape(.path))]
    Change { path: PathBuf, source: Refusal },
    #[error("{} has the removed commands again. Another program wrote them back", escape(.0))]
    CameBack(PathBuf),
    #[error("the standard input can be read and not changed. Name the file")]
    StandardInput,
    #[error("cannot tell which program wrote {}. Say so with --program", escape(.0))]
    UnknownProgram(PathBuf),
}

/// Something that was not looked at, and why.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Note {
    #[error("not checked: {}, the history of {program}, which this program cannot read", escape(.path))]
    Unsupported {
        path: PathBuf,
        program: &'static str,
    },
    #[error("not checked: {}, because it is compressed or encrypted", escape(.0))]
    Packed(PathBuf),
    #[error("not checked: the history that line {line} of {} names, because that line is not simple enough. Name the file", escape(.path))]
    Unresolved { path: PathBuf, line: usize },
    #[error("not checked: commands that {program} has not saved yet, because it is open {}{}", times(*.count), save_now(*.program))]
    Unsaved { program: Program, count: usize },
    #[error("{program} is open {} and still knows the removed commands. {}", times(*.count), forget(*.program))]
    Remembers { program: Program, count: usize },
    #[error("{} is in a Git repository, and its older versions can still have the secrets", escape(.0))]
    Repository(PathBuf),
    #[error("{} has secrets, and its permissions let other users read it", escape(.0))]
    Readable(PathBuf),
}

/// How a shell is told to save what it has in memory.
pub const SAVE_BASH: &str = "history -a";
pub const SAVE_ZSH: &str = "fc -AI";
/// How a shell is told to read its history again and to forget the rest.
pub const RELOAD_BASH: &str = "history -c; history -r";
pub const RELOAD_ZSH: &str = "() { local size=$HISTSIZE; HISTSIZE=0; HISTSIZE=$size; fc -R }";
pub const RELOAD_FISH: &str = "exec fish";

fn save_now(program: Program) -> String {
    match program {
        Program::Bash => format!(". This saves them: {SAVE_BASH}"),
        Program::Zsh => format!(". This saves them: {SAVE_ZSH}"),
        _ => String::new(),
    }
}

fn forget(program: Program) -> String {
    match program {
        Program::Bash => {
            format!("This makes it forget them, and what it has not saved: {RELOAD_BASH}")
        }
        Program::Zsh => {
            format!("This makes it forget them, and what it has not saved: {RELOAD_ZSH}")
        }
        Program::Fish => format!("This makes it forget them: {RELOAD_FISH}"),
        Program::PowerShell => "Close it".to_owned(),
        _ => "It writes them back when it saves its history. Close it and remove them again"
            .to_owned(),
    }
}

fn times(count: usize) -> String {
    match count {
        1 => "once".to_owned(),
        2 => "twice".to_owned(),
        _ => format!("{count} times"),
    }
}

/// Writes a message to stderr. There is nowhere to report a failure to do so.
pub fn complain(message: &impl Display) {
    let _ = writeln!(io::stderr(), "histsecret: {message}");
}

/// Writes a path so that no name can break a line or control a terminal.
pub fn escape(path: impl AsRef<Path>) -> String {
    use std::os::unix::ffi::OsStrExt;
    let bytes = path.as_ref().as_os_str().as_bytes();
    escape_bytes(&bytes.iter().fold(Vec::new(), |mut all, byte| {
        if *byte == b'\\' {
            all.push(b'\\');
        }
        all.push(*byte);
        all
    }))
}

/// Writes control characters, characters that are invisible or reorder text,
/// and bytes that are not UTF-8 as escapes.
pub fn escape_bytes(bytes: &[u8]) -> String {
    let mut text = String::new();
    for chunk in bytes.utf8_chunks() {
        for character in chunk.valid().chars() {
            if character.is_control() || deceives(character) {
                text.extend(character.escape_default());
            } else {
                text.push(character);
            }
        }
        for byte in chunk.invalid() {
            let _ = write!(text, "\\x{byte:02x}");
        }
    }
    text
}

fn deceives(character: char) -> bool {
    matches!(
        character,
        '\u{ad}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{180e}' | '\u{3164}' | '\u{feff}' | '\u{ffa0}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{fff0}'..='\u{fffb}'
            | '\u{e0000}'..='\u{e0fff}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;

    #[test]
    fn escapes_what_a_terminal_would_obey_or_hide() {
        assert_eq!(escape("plain name \u{e9}"), "plain name \u{e9}");
        assert_eq!(escape("a\nb\u{1b}[31m"), "a\\nb\\u{1b}[31m");
        assert_eq!(escape("back\\slash"), "back\\\\slash");
        assert_eq!(
            escape("\u{202e}gpj.exe\u{200b}"),
            "\\u{202e}gpj.exe\\u{200b}"
        );
        assert_eq!(escape(OsStr::from_bytes(b"a\xffb")), "a\\xffb");
    }
}

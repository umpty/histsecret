//! What can go wrong with one history, and what the user should know about.

use std::fmt::{Display, Write as _};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use crate::program::Program;
use crate::save::Refusal;
use crate::settings::Rewrites;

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
    #[error("not followed: {}, because that takes more than reading. A history that is only named there is not known", lines_of(.path, .lines))]
    Skipped { path: PathBuf, lines: Vec<usize> },
    #[error("not read: {}, because settings of more than 1 MiB are not read. A history that they name is not known", escape(.0))]
    LargeSettings(PathBuf),
    #[error("not checked: commands that {program} has not saved yet, because it is open {}{}", times(*.count), save_now(*.program))]
    Unsaved { program: Program, count: usize },
    #[error("{program} is open {} and {}. {}", times(*.count), remembers(*.rewrites), forget(*.program, *.rewrites))]
    Remembers {
        program: Program,
        count: usize,
        rewrites: Rewrites,
    },
    #[error("{} is in a Git repository, and its older versions can still have the secrets", escape(.0))]
    Repository(PathBuf),
    #[error("{} has secrets, and its permissions let other users read it", escape(.0))]
    Readable(PathBuf),
}

/// How a shell is told to save what it has in memory.
pub const SAVE_BASH: &str = "history -a";
pub const SAVE_ZSH: &str = "fc -AI";
/// What is entered in an open shell to save everything, remove the secrets, and
/// forget what was removed before the next prompt.
pub const REMOVE_BASH: &str = "history -a; histsecret remove --yes; history -c; history -r";
pub const REMOVE_ZSH: &str = "fc -AI; histsecret remove --yes; () { local size=$HISTSIZE; HISTSIZE=0; HISTSIZE=$size; fc -R }";
pub const RELOAD_FISH: &str = "exec fish";

fn save_now(program: Program) -> String {
    match program {
        Program::Bash => format!(". This saves them: {SAVE_BASH}"),
        Program::Zsh => format!(". This saves them: {SAVE_ZSH}"),
        _ => String::new(),
    }
}

fn remembers(rewrites: Rewrites) -> &'static str {
    match rewrites {
        Rewrites::No => "still knows the removed commands",
        Rewrites::Yes => "writes the removed commands back",
        Rewrites::Unknown => {
            "can write the removed commands back, because not all of its settings are understood"
        }
    }
}

fn forget(program: Program, rewrites: Rewrites) -> String {
    let removes = "In every one of them, this removes the commands and makes it forget them:";
    match program {
        Program::Bash => format!("{removes} {REMOVE_BASH}"),
        Program::Zsh => format!("{removes} {REMOVE_ZSH}"),
        Program::Fish => format!("This makes it forget them: {RELOAD_FISH}"),
        _ if rewrites == Rewrites::No => "Close it".to_owned(),
        _ => "Close it and remove them again".to_owned(),
    }
}

/// `line 3 of ~/.zshrc` or `lines 3, 9 and 12 of ~/.zshrc`.
fn lines_of(path: &Path, lines: &[usize]) -> String {
    const MOST: usize = 8;
    let mut numbers: Vec<String> = lines.iter().take(MOST).map(usize::to_string).collect();
    if lines.len() > MOST {
        numbers.push(format!("{} others", lines.len() - MOST));
    }
    let last = numbers.pop().unwrap_or_default();
    let path = escape(path);
    if numbers.is_empty() {
        format!("line {last} of {path}")
    } else {
        format!("lines {} and {last} of {path}", numbers.join(", "))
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

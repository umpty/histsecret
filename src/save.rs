//! Replaces a history while the programs that write it may be running.

mod attributes;
mod lock;

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use crate::program::Program;
use lock::Locks;

/// What a new version is called until it takes the place of the history. A run
/// that was killed can leave it behind. It never holds a removed secret.
pub const UNFINISHED: &str = ".histsecret-new";

/// How often a history is read again that others change all the time.
const ATTEMPTS: usize = 20;
/// How long programs that opened the old file before it was replaced get to
/// finish their writing.
const LAST_WRITES: [Duration; 3] = [
    Duration::ZERO,
    Duration::from_millis(20),
    Duration::from_millis(80),
];

/// Why a history was left as it was, or is not as it should be.
#[derive(Debug, thiserror::Error)]
pub enum Refusal {
    #[error("{0}")]
    System(#[from] io::Error),
    #[error("it belongs to another user")]
    OtherOwner,
    #[error("it is marked as read-only")]
    ReadOnly,
    #[error("it has {0} names, and the others would keep the secrets. Remove those first")]
    HardLinks(u64),
    #[error("another program has kept it locked")]
    Locked,
    #[error("it changes all the time")]
    Busy,
    #[error("its other commands would not survive that")]
    WouldDamage,
    #[error("stopped")]
    Stopped,
}

/// Makes the new content of a history from what is in it now.
pub type Edit<'a> = dyn FnMut(&[u8]) -> Result<Option<Vec<u8>>, Refusal> + 'a;

/// Replaces the content of a history by what `edit` makes of it. `edit` is
/// called again when the history changed in the meantime, and returns nothing
/// when there is nothing to do. Returns whether the file was replaced.
pub fn save(
    path: &Path,
    program: Program,
    stop: &AtomicBool,
    edit: &mut Edit,
) -> Result<bool, Refusal> {
    let given = path;
    let path = &fs::canonicalize(given)?;
    let _locks = Locks::take(path, given, program, stop)?;
    let unfinished = Unfinished::new(path);
    let mut is_replaced = false;
    let mut newer: Option<Vec<u8>> = None;
    for _ in 0..ATTEMPTS {
        if stop.load(Ordering::Relaxed) {
            return Err(Refusal::Stopped);
        }
        let mut old = File::open(path)?;
        check(&old)?;
        let before = content(&mut old)?;
        let after = match newer.take() {
            Some(newer) => edit(&newer)?.unwrap_or(newer),
            None => match edit(&before)? {
                Some(after) => after,
                None => return Ok(is_replaced),
            },
        };
        let mut new = unfinished.write(&old, &after)?;
        if content(&mut old)? != before || !is_same(&old, path)? {
            continue;
        }
        fs::rename(&unfinished.path, path)?;
        sync_directory(path)?;
        is_replaced = true;
        // zsh and fish write under the lock that is held here.
        let waits = match program {
            Program::Zsh | Program::Fish => &LAST_WRITES[..1],
            _ => &LAST_WRITES[..],
        };
        newer = add_last_writes(&mut old, &before, &mut new, edit, waits)?;
        if newer.is_none() {
            return Ok(true);
        }
    }
    Err(Refusal::Busy)
}

/// Removes what a run that was killed left behind. The lock tells that no other
/// run is working on it.
pub fn clean_up(path: &Path, program: Program, stop: &AtomicBool) -> Result<bool, Refusal> {
    let path = &fs::canonicalize(path)?;
    let unfinished = Unfinished::new(path);
    if fs::symlink_metadata(&unfinished.path).is_err() {
        return Ok(false);
    }
    let _locks = Locks::take(path, path, program, stop)?;
    fs::remove_file(&unfinished.path)?;
    Ok(true)
}

/// Whether the history could be replaced now, without doing it.
pub fn examine(path: &Path) -> Result<(), Refusal> {
    let path = &fs::canonicalize(path)?;
    check(&File::open(path)?)?;
    let directory = path.parent().unwrap_or(path);
    rustix::fs::access(directory, rustix::fs::Access::WRITE_OK).map_err(io::Error::from)?;
    Ok(())
}

/// Whether a directory above the file is a Git repository.
pub fn is_in_repository(path: &Path) -> bool {
    fs::canonicalize(path).is_ok_and(|path| {
        path.ancestors()
            .skip(1)
            .any(|directory| directory.join(".git").exists())
    })
}

fn check(file: &File) -> Result<(), Refusal> {
    let details = file.metadata()?;
    let user = rustix::process::geteuid();
    if details.uid() != user.as_raw() && !user.is_root() {
        return Err(Refusal::OtherOwner);
    }
    if details.mode() & 0o200 == 0 {
        return Err(Refusal::ReadOnly);
    }
    if details.nlink() > 1 {
        return Err(Refusal::HardLinks(details.nlink()));
    }
    Ok(())
}

fn content(file: &mut File) -> io::Result<Vec<u8>> {
    let mut content = Vec::new();
    file.seek(SeekFrom::Start(0))?;
    file.read_to_end(&mut content)?;
    Ok(content)
}

fn is_same(file: &File, path: &Path) -> io::Result<bool> {
    let (open, named) = (file.metadata()?, fs::metadata(path)?);
    Ok((open.dev(), open.ino()) == (named.dev(), named.ino()))
}

/// A shell that does not know the locks can have opened the old file just
/// before it was replaced. What it still appends there is added to the new one.
/// When it wrote the whole file again, that is returned, because it is newer
/// than what was saved here.
fn add_last_writes(
    old: &mut File,
    before: &[u8],
    new: &mut File,
    edit: &mut Edit,
    waits: &[Duration],
) -> Result<Option<Vec<u8>>, Refusal> {
    let mut known = before.to_vec();
    let mut is_rewritten = false;
    for wait in waits {
        std::thread::sleep(*wait);
        let now = content(old)?;
        is_rewritten |= !now.starts_with(&known);
        if !is_rewritten && now.len() > known.len() {
            let added = &now[known.len()..];
            new.write_all(&edit(added)?.unwrap_or_else(|| added.to_vec()))?;
            new.sync_all()?;
        }
        known = now;
    }
    Ok((is_rewritten && !known.is_empty()).then_some(known))
}

fn sync_directory(path: &Path) -> io::Result<()> {
    match path.parent() {
        Some(directory) => File::open(directory)?.sync_all(),
        None => Ok(()),
    }
}

/// The new version before it has the name of the history. It is removed when
/// it does not get there.
struct Unfinished {
    path: PathBuf,
}

impl Unfinished {
    fn new(path: &Path) -> Self {
        let mut name = OsString::from(path);
        name.push(UNFINISHED);
        Self {
            path: PathBuf::from(name),
        }
    }

    /// A new file that only the owner can read, also when a link has its name.
    fn create(&self) -> io::Result<File> {
        match fs::remove_file(&self.path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        OpenOptions::new()
            .append(true)
            .create_new(true)
            .mode(0o600)
            .open(&self.path)
    }

    fn write(&self, old: &File, content: &[u8]) -> Result<File, Refusal> {
        let mut file = self.create()?;
        file.write_all(content)?;
        attributes::copy(old, &file)?;
        file.sync_all()?;
        Ok(file)
    }
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests;

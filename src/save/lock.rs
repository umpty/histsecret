//! The locks that the programs themselves use on their histories.

use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rustix::fs::{FlockOperation, fcntl_lock, flock};
use rustix::io::Errno;
use rustix::process::{Pid, test_kill_process};

use super::Refusal;
use crate::problem::{complain, escape};
use crate::program::Program;

const PATIENCE: Duration = Duration::from_secs(12);
const PAUSE: Duration = Duration::from_millis(20);
/// Longer than a shell needs to save its history.
const SOON: Duration = Duration::from_secs(1);
/// zsh takes a lock that is older than this for one that was left behind.
const OLDEST_ZSH_LOCK: Duration = Duration::from_secs(10);

/// Held until it is dropped.
pub(super) struct Locks {
    files: Vec<File>,
    pub(super) links: Vec<PathBuf>,
}

impl Locks {
    /// Locks the directory, which keeps other runs of this program and new
    /// versions of fish away, and what the program locks besides.
    pub(super) fn take(
        path: &Path,
        given: &Path,
        program: Program,
        stop: &AtomicBool,
    ) -> Result<Self, Refusal> {
        let mut locks = Self {
            files: Vec::new(),
            links: Vec::new(),
        };
        let exclusive = FlockOperation::NonBlockingLockExclusive;
        if let Some(directory) = path.parent() {
            let directory = File::open(directory)?;
            wait(path, stop, || {
                flock(&directory, exclusive).map_err(io::Error::from)
            })?;
            locks.files.push(directory);
        }
        if program == Program::Fish {
            let file = File::open(path)?;
            wait(path, stop, || {
                flock(&file, exclusive).map_err(io::Error::from)
            })?;
            locks.files.push(file);
        }
        if program == Program::Zsh {
            locks.zsh(path, stop)?;
            // zsh locks the name that HISTFILE has, which can be a link. The same
            // name can also be reached through a link to a directory above it.
            let real_name = given
                .parent()
                .and_then(|directory| fs::canonicalize(directory).ok())
                .zip(given.file_name())
                .map(|(directory, name)| directory.join(name));
            if let Some(name) = real_name.filter(|name| name != path) {
                locks.zsh(&name, stop)?;
            }
            let file = OpenOptions::new().read(true).write(true).open(path);
            if let Ok(file) = file {
                wait(path, stop, || {
                    fcntl_lock(&file, exclusive).map_err(io::Error::from)
                })?;
                locks.files.push(file);
            }
        }
        Ok(locks)
    }

    fn zsh(&mut self, path: &Path, stop: &AtomicBool) -> Result<(), Refusal> {
        let mut name = OsString::from(path);
        name.push(".LOCK");
        let link = PathBuf::from(name);
        let target = format!("/pid-{}{}", std::process::id(), host());
        wait(path, stop, || {
            match std::os::unix::fs::symlink(&target, &link) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                    remove_if_left(&link);
                    Err(io::ErrorKind::WouldBlock.into())
                }
                result => result,
            }
        })?;
        self.links.push(link);
        Ok(())
    }
}

impl Drop for Locks {
    fn drop(&mut self) {
        for link in &self.links {
            let _ = fs::remove_file(link);
        }
    }
}

fn host() -> String {
    let system = rustix::system::uname();
    format!("/host-{}", system.nodename().to_string_lossy())
}

/// Removes a lock that is old, or of a process that is gone.
fn remove_if_left(link: &Path) {
    let age = fs::symlink_metadata(link)
        .and_then(|details| details.modified())
        .ok()
        .and_then(|time| time.elapsed().ok());
    if age.is_some_and(|age| age > OLDEST_ZSH_LOCK) || is_owner_gone(link) {
        let _ = fs::remove_file(link);
    }
}

fn is_owner_gone(link: &Path) -> bool {
    let target = fs::read_link(link).unwrap_or_default();
    let id = target
        .to_str()
        .and_then(|target| target.strip_prefix("/pid-")?.strip_suffix(&host()))
        .and_then(|id| Pid::from_raw(id.parse().ok()?));
    id.is_some_and(|id| test_kill_process(id) == Err(Errno::SRCH))
}

/// Tries until it works. A file system without locks has no other program that
/// could hold one.
fn wait(
    path: &Path,
    stop: &AtomicBool,
    mut lock: impl FnMut() -> io::Result<()>,
) -> Result<(), Refusal> {
    let start = Instant::now();
    let mut is_told = false;
    loop {
        match lock() {
            Ok(()) => return Ok(()),
            Err(error) => match Errno::from_io_error(&error) {
                Some(Errno::NOTSUP | Errno::NOLCK | Errno::NOSYS) => return Ok(()),
                Some(Errno::AGAIN | Errno::ACCESS | Errno::INTR) => {}
                None if error.kind() == io::ErrorKind::WouldBlock => {}
                _ => return Err(error.into()),
            },
        }
        if stop.load(Ordering::Relaxed) {
            return Err(Refusal::Stopped);
        }
        if start.elapsed() > SOON && !is_told {
            is_told = true;
            complain(&format!(
                "waiting, because another program keeps {} locked",
                escape(path)
            ));
        }
        if start.elapsed() > PATIENCE {
            return Err(Refusal::Locked);
        }
        std::thread::sleep(PAUSE);
    }
}

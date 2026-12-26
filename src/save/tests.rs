use super::*;
use std::os::unix::fs::PermissionsExt;

static STOP: AtomicBool = AtomicBool::new(false);

fn file(content: &str) -> (tempfile::TempDir, PathBuf) {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("history");
    fs::write(&path, content).unwrap();
    (directory, path)
}

/// Takes every line with an `x` out.
#[expect(clippy::unnecessary_wraps, reason = "the signature is that of an edit")]
fn without_x(content: &[u8]) -> Result<Option<Vec<u8>>, Refusal> {
    let left: Vec<u8> = content
        .split_inclusive(|byte| *byte == b'\n')
        .filter(|line| !line.contains(&b'x'))
        .flatten()
        .copied()
        .collect();
    Ok((left.len() < content.len()).then_some(left))
}

fn append(path: &Path, text: &str) {
    let mut file = OpenOptions::new().append(true).open(path).unwrap();
    file.write_all(text.as_bytes()).unwrap();
}

#[test]
fn a_line_added_before_the_replacement_is_kept() {
    for program in [Program::Bash, Program::Zsh, Program::Fish] {
        let (directory, path) = file("a\nx\n");
        let mut calls = 0;
        let mut edit = |content: &[u8]| {
            calls += 1;
            if calls == 1 {
                append(&path, "b\nx2\n");
            }
            without_x(content)
        };
        assert!(save(&path, program, &STOP, &mut edit).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), "a\nb\n");
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    }
}

#[test]
fn a_file_that_took_its_place_is_read_again() {
    let (directory, path) = file("a\nx\n");
    let mut calls = 0;
    let mut edit = |content: &[u8]| {
        calls += 1;
        if calls == 1 {
            let other = directory.path().join("other");
            fs::write(&other, "a\nx\nnew\n").unwrap();
            fs::rename(other, &path).unwrap();
        }
        without_x(content)
    };
    assert!(save(&path, Program::Bash, &STOP, &mut edit).unwrap());
    assert_eq!(fs::read_to_string(&path).unwrap(), "a\nnew\n");
}

#[test]
fn what_is_written_to_the_old_file_afterwards_is_added() {
    let (directory, path) = file("a\nx\n");
    let mut old = File::open(&path).unwrap();
    let new_path = directory.path().join("new");
    fs::write(&new_path, "a\n").unwrap();
    let mut new = OpenOptions::new().append(true).open(&new_path).unwrap();
    append(&path, "b\nx2\n");
    let newer = add_last_writes(&mut old, b"a\nx\n", &mut new, &mut without_x, &LAST_WRITES);
    assert_eq!(newer.unwrap(), None);
    assert_eq!(fs::read_to_string(&new_path).unwrap(), "a\nb\n");
}

#[test]
fn a_whole_new_content_of_the_old_file_counts() {
    let (directory, path) = file("a\nx\n");
    let mut old = File::open(&path).unwrap();
    let mut new = File::create(directory.path().join("new")).unwrap();
    fs::write(&path, "b\nc\n").unwrap();
    let newer = add_last_writes(&mut old, b"a\nx\n", &mut new, &mut without_x, &LAST_WRITES);
    assert_eq!(newer.unwrap().unwrap(), b"b\nc\n");
    fs::write(&path, "").unwrap();
    let newer = add_last_writes(&mut old, b"a\nx\n", &mut new, &mut without_x, &LAST_WRITES);
    assert_eq!(newer.unwrap(), None);
}

#[test]
fn a_file_that_never_rests_is_left_alone() {
    let (directory, path) = file("a\nx\n");
    let mut edit = |content: &[u8]| {
        append(&path, "x\n");
        without_x(content)
    };
    let result = save(&path, Program::Bash, &STOP, &mut edit);
    assert!(matches!(result, Err(Refusal::Busy)));
    assert!(fs::read_to_string(&path).unwrap().starts_with("a\nx\nx\n"));
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
}

#[test]
fn a_signal_stops_before_anything_is_changed() {
    let (_directory, path) = file("a\nx\n");
    let stopped = AtomicBool::new(true);
    let result = save(&path, Program::Zsh, &stopped, &mut without_x);
    assert!(matches!(result, Err(Refusal::Stopped)));
    assert_eq!(fs::read_to_string(&path).unwrap(), "a\nx\n");
}

#[test]
fn the_new_file_has_the_attributes_of_the_old_one() {
    let (_directory, path) = file("a\nx\n");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    let old = File::open(&path).unwrap();
    let name = if cfg!(target_os = "macos") {
        "test"
    } else {
        "user.test"
    };
    let flags = rustix::fs::XattrFlags::empty();
    let has_attributes = rustix::fs::fsetxattr(&old, name, b"value", flags).is_ok();
    save(&path, Program::Bash, &STOP, &mut without_x).unwrap();
    let new = File::open(&path).unwrap();
    assert_eq!(new.metadata().unwrap().mode() & 0o777, 0o644);
    if has_attributes {
        let mut value = [0; 16];
        let length = rustix::fs::fgetxattr(&new, name, &mut value[..]).unwrap();
        assert_eq!(&value[..length], b"value");
    }
}

#[test]
fn a_lock_that_zsh_left_behind_is_taken_over() {
    let (directory, path) = file("a\nx\n");
    let lock = directory.path().join("history.LOCK");
    std::os::unix::fs::symlink("/pid-1/host-x", &lock).unwrap();
    let long_ago = rustix::fs::Timespec {
        tv_sec: 1_000_000,
        tv_nsec: 0,
    };
    let times = rustix::fs::Timestamps {
        last_access: long_ago,
        last_modification: long_ago,
    };
    let flags = rustix::fs::AtFlags::SYMLINK_NOFOLLOW;
    rustix::fs::utimensat(rustix::fs::CWD, &lock, &times, flags).unwrap();
    save(&path, Program::Zsh, &STOP, &mut without_x).unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "a\n");
    assert!(fs::symlink_metadata(&lock).is_err());
}

#[test]
fn waits_for_every_lock_that_a_program_can_hold() {
    use rustix::fs::{FlockOperation, fcntl_lock, flock};
    let exclusive = FlockOperation::LockExclusive;
    for (program, name) in [
        (Program::Fish, "."),
        (Program::Fish, "history"),
        (Program::Zsh, "history"),
        (Program::Bash, "."),
    ] {
        let (directory, path) = file("a\nx\n");
        let locked = OpenOptions::new()
            .read(true)
            .write(name != ".")
            .open(directory.path().join(name))
            .unwrap();
        // The lock of fcntl belongs to the process, so another one takes it.
        let mut other = None;
        if program == Program::Zsh {
            if fcntl_lock(&locked, FlockOperation::NonBlockingLockExclusive).is_err() {
                continue;
            }
            drop(locked);
            let script = "import fcntl,sys;f=open(sys.argv[1],'r+');fcntl.lockf(f,fcntl.LOCK_EX);print('ok',flush=True);sys.stdin.read()";
            let child = std::process::Command::new("python3")
                .args(["-c", script])
                .arg(&path)
                .stdin(std::process::Stdio::piped())
                .stdout(std::process::Stdio::piped())
                .spawn();
            let Ok(mut child) = child else { continue };
            child
                .stdout
                .as_mut()
                .unwrap()
                .read_exact(&mut [0; 2])
                .unwrap();
            other = Some(child);
        } else {
            flock(&locked, exclusive).unwrap();
        }
        let stopped = AtomicBool::new(false);
        let result = std::thread::scope(|scope| {
            let run = scope.spawn(|| save(&path, program, &stopped, &mut without_x));
            std::thread::sleep(Duration::from_millis(200));
            assert!(!run.is_finished(), "{program} {name}");
            stopped.store(true, Ordering::Relaxed);
            run.join().unwrap()
        });
        assert!(matches!(result, Err(Refusal::Stopped)), "{program} {name}");
        assert_eq!(fs::read_to_string(&path).unwrap(), "a\nx\n");
        if let Some(mut other) = other {
            other.kill().unwrap();
            other.wait().unwrap();
        }
    }
}

#[test]
fn the_unfinished_version_is_private_and_not_a_link_to_another_file() {
    let (directory, path) = file("a\n");
    let unfinished = Unfinished::new(&path);
    std::os::unix::fs::symlink(directory.path().join("history"), &unfinished.path).unwrap();
    let new = unfinished.create().unwrap();
    assert_eq!(new.metadata().unwrap().mode() & 0o777, 0o600);
    assert!(!fs::symlink_metadata(&unfinished.path).unwrap().is_symlink());
    assert_eq!(fs::read_to_string(&path).unwrap(), "a\n");
}

/// zsh locks the name in `HISTFILE`, also when that is a link.
#[test]
fn waits_for_a_lock_on_the_name_of_a_link() {
    let (directory, path) = file("a\nx\n");
    let link = directory.path().join("link");
    std::os::unix::fs::symlink(&path, &link).unwrap();
    std::os::unix::fs::symlink("/pid-1/host-x", directory.path().join("link.LOCK")).unwrap();
    let stopped = AtomicBool::new(false);
    let result = std::thread::scope(|scope| {
        let run = scope.spawn(|| save(&link, Program::Zsh, &stopped, &mut without_x));
        std::thread::sleep(Duration::from_millis(200));
        assert!(!run.is_finished());
        stopped.store(true, Ordering::Relaxed);
        run.join().unwrap()
    });
    assert!(matches!(result, Err(Refusal::Stopped)));
}

/// On macOS `/tmp` is a link, and a lock that is taken twice waits for itself.
#[test]
fn a_directory_behind_a_link_is_locked_once() {
    let (directory, path) = file("a\nx\n");
    let other = tempfile::tempdir().unwrap();
    let link = other.path().join("home");
    std::os::unix::fs::symlink(directory.path(), &link).unwrap();
    let real = fs::canonicalize(&path).unwrap();
    let locks = Locks::take(&real, &link.join("history"), Program::Zsh, &STOP).unwrap();
    assert_eq!(locks.links.len(), 1);
    drop(locks);
    assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    let second = directory.path().join("second");
    std::os::unix::fs::symlink(&path, &second).unwrap();
    let locks = Locks::take(&real, &second, Program::Zsh, &STOP).unwrap();
    assert_eq!(locks.links.len(), 2);
}

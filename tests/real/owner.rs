//! What only the system shows: other users, which needs root, and the order of
//! the calls, which needs strace.

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, chown};
use std::os::unix::process::CommandExt;

use crate::common::{Home, secret};
use crate::has;

const SOMEBODY: u32 = 1234;

#[test]
fn a_history_keeps_its_owner_and_others_cannot_replace_it() {
    let home = Home::with(&[(".bash_history", &format!("ls\nTOKEN={}\n", secret(1)))]);
    let path = home.path(".bash_history");
    if fs::metadata(&path).unwrap().uid() != 0 {
        println!("left out: root");
        return;
    }
    let everybody = |mode| fs::Permissions::from_mode(mode);
    fs::set_permissions(home.path("."), everybody(0o777)).unwrap();
    fs::set_permissions(&path, everybody(0o666)).unwrap();
    let mut command = home.command(&["remove", "--yes"]);
    let output = command.uid(SOMEBODY).gid(SOMEBODY).output().unwrap();
    let message = String::from_utf8(output.stderr).unwrap();
    assert_eq!(output.status.code(), Some(1), "{message}");
    assert!(message.contains("it belongs to another user"), "{message}");
    assert!(home.text(".bash_history").contains("TOKEN"));

    chown(&path, Some(SOMEBODY), Some(SOMEBODY)).unwrap();
    home.run(&["remove", "--yes"]);
    assert_eq!(home.text(".bash_history"), "ls\n");
    let details = fs::metadata(&path).unwrap();
    assert_eq!(
        (details.uid(), details.gid(), details.mode() & 0o777),
        (SOMEBODY, SOMEBODY, 0o666)
    );
}

/// After a power cut the history is the old one or the new one, and never empty.
#[test]
fn the_new_file_is_on_the_disk_before_it_has_the_name() {
    if !has("strace") {
        return;
    }
    let home = Home::with(&[(".bash_history", &format!("ls\nTOKEN={}\n", secret(1)))]);
    let calls = home.path("calls");
    let mut command = home.around("strace");
    command
        .args([
            "-f",
            "-y",
            "-e",
            "trace=/^(fsync|fdatasync|rename.*)$",
            "-o",
        ])
        .arg(&calls)
        .args([env!("CARGO_BIN_EXE_histsecret"), "remove", "--yes"]);
    let output = command.output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let calls = home.text("calls");
    let at = |wanted: &str| {
        let is_wanted = |line: &str| wanted.split(' ').all(|part| line.contains(part));
        calls
            .lines()
            .position(is_wanted)
            .unwrap_or_else(|| panic!("no {wanted} in {calls}"))
    };
    let directory = format!(
        "fsync( {}>",
        home.path("").display().to_string().trim_end_matches('/')
    );
    assert!(
        at("fsync( .histsecret-new>") < at("rename .histsecret-new\""),
        "{calls}"
    );
    assert!(at("rename .histsecret-new\"") < at(&directory), "{calls}");
}

/// What a shell still writes to the old file just after it was replaced is on the
/// disk too, before the run ends.
#[test]
fn what_is_added_at_the_last_moment_is_on_the_disk() {
    use std::io::Write;

    if !has("strace") {
        return;
    }
    let home = Home::with(&[(".bash_history", &format!("ls\nTOKEN={}\n", secret(1)))]);
    let path = home.path(".bash_history");
    let before = fs::metadata(&path).unwrap().ino();
    let mut old = fs::OpenOptions::new().append(true).open(&path).unwrap();
    let mut command = home.around("strace");
    command
        .args(["-f", "-y", "-e", "trace=/^(write|fsync|rename.*)$", "-o"])
        .arg(home.path("calls"))
        .args([env!("CARGO_BIN_EXE_histsecret"), "remove", "--yes"]);
    let silent = || std::process::Stdio::null();
    let mut child = command.stdout(silent()).stderr(silent()).spawn().unwrap();
    while fs::metadata(&path).unwrap().ino() == before {
        assert!(child.try_wait().unwrap().is_none(), "it was not replaced");
        std::hint::spin_loop();
    }
    old.write_all(b"echo late\n").unwrap();
    child.wait().unwrap();
    assert_eq!(home.text(".bash_history"), "ls\necho late\n");
    let calls = home.text("calls");
    let written = calls.lines().position(|line| line.contains("echo late"));
    let after = calls.lines().skip(written.expect("it is written") + 1);
    let is_synced = |line: &str| line.contains("fsync(") && line.contains("/.bash_history>");
    assert!(after.into_iter().any(is_synced), "{calls}");
}

//! What another user may and may not do. Needs to be started by root.

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, chown};
use std::os::unix::process::CommandExt;

use crate::common::{Home, secret};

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

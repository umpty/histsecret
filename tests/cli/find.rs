use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};

use crate::common::{Home, secret};

#[test]
fn lists_masked_commands_with_line_and_date() {
    let home = Home::with(&[(
        ".zsh_history",
        &format!(
            ": 1700000000:0;ls\n: 1700000100:0;mysql -uroot -p{} shop\n",
            secret(1)
        ),
    )]);
    let run = home.run(&["find"]);
    assert_eq!(run.code, Some(1));
    let expected = format!(
        "{} (zsh)\n      2  2023-11-14  mysql -uroot -p******** shop\n\nReplace these",
        home.path(".zsh_history").display()
    );
    assert!(run.stdout.starts_with(&expected), "{}", run.stdout);
    assert!(
        run.stdout.contains("  MySQL password  the database server"),
        "{}",
        run.stdout
    );
    assert!(
        run.stderr
            .contains("1 command with a secret and 0 with possibly one, in 1 history")
    );
}

#[test]
fn a_clean_history_exits_with_zero() {
    let home = Home::with(&[(".bash_history", "ls\ncd\n")]);
    let run = home.run(&["find", "--quiet"]);
    assert_eq!((run.code, run.stdout.as_str()), (Some(0), ""));
    let run = Home::new().run(&["find"]);
    assert_eq!((run.code, run.stdout.as_str()), (Some(0), ""));
    assert!(run.stderr.contains("in 0 histories"), "{}", run.stderr);
}

#[test]
fn what_is_only_possible_does_not_change_the_exit_code() {
    let home = Home::with(&[(".bash_history", "ls\nTr0ub4dor&3\n")]);
    let run = home.run(&["find"]);
    assert_eq!(run.code, Some(0));
    assert!(
        run.stdout.starts_with("Possibly a secret:\n"),
        "{}",
        run.stdout
    );
    assert!(run.stdout.contains("      2  ********\n"), "{}", run.stdout);
    let run = home.run(&["find", "--quiet"]);
    assert_eq!((run.code, run.stdout.as_str()), (Some(0), ""));
}

#[test]
fn json_has_one_object_per_command() {
    let home = Home::with(&[(
        ".local/share/fish/fish_history",
        &format!(
            "- cmd: mysql -uroot -p{} shop\n  when: 1700000000\n",
            secret(2)
        ),
    )]);
    let run = home.run(&["find", "--json"]);
    assert_eq!(run.code, Some(1));
    let line: serde_json::Value = serde_json::from_str(&run.stdout).unwrap();
    assert_eq!(line["program"], "fish");
    assert_eq!(line["line"], 1);
    assert_eq!(line["time"], "2023-11-14T22:13:20Z");
    assert_eq!(line["certain"], true);
    assert_eq!(line["command"], "mysql -uroot -p******** shop");
    assert_eq!(line["secrets"][0]["kind"], "mysql-password");
}

#[test]
fn finds_histories_where_the_shell_puts_them() {
    let line = |number| format!("export TOKEN={}\n", secret(number));
    let home = Home::with(&[
        (
            ".zshrc",
            "HISTFILE=\"${XDG_STATE_HOME:-$HOME/.state}/zsh-lines\"\n",
        ),
        (
            ".bashrc",
            "[ -z x ] || export HISTFILE=~/.other\nHISTFILE=$(date +%F)\n# HISTFILE=$(x)\n",
        ),
        (".state/zsh-lines", &line(1)),
        (".other", &line(2)),
        (".bash_history.old", &line(3)),
        ("sql", &format!("alter role a password '{}';\n", secret(4))),
        (".zsh_sessions/A.historynew", &line(5)),
        (".bash_sessions/B.history", &line(6)),
        (".sh_history", "x"),
    ]);
    let mut command = home.command(&["find", "--json"]);
    let output = command
        .env("PSQL_HISTORY", home.path("sql"))
        .output()
        .unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    for name in [
        "/.state/zsh-lines\"",
        "/.other\"",
        "/.bash_history.old\"",
        "/sql\"",
        "/A.historynew\"",
        "/B.history\"",
    ] {
        assert!(text.contains(name), "{name}: {text}");
    }
    let notes = String::from_utf8(output.stderr).unwrap();
    assert!(
        notes.contains("not checked: the history that line 2 of"),
        "{notes}"
    );
    assert_eq!(notes.matches("the history that line").count(), 1, "{notes}");
    assert!(notes.contains("the history of ksh"), "{notes}");
}

#[test]
fn reads_named_files_and_standard_input() {
    let home = Home::with(&[("notes", &format!(": 1700000000:0;TOKEN={}\n", secret(1)))]);
    let run = home.run(&["find", "notes"]);
    assert_eq!(run.code, Some(1));
    assert!(run.stdout.starts_with("notes (zsh)\n"), "{}", run.stdout);
    let input = format!("TOKEN={}\n", secret(1));
    let run = home.run_with_input(&["find", "--program", "bash", "-"], input.as_bytes());
    assert_eq!(run.code, Some(1));
    let run = home.run_with_input(&["find", "-"], input.as_bytes());
    assert_eq!(run.code, Some(3));
    assert!(
        run.stderr.contains("Say so with --program"),
        "{}",
        run.stderr
    );
}

#[test]
fn what_cannot_be_read_is_named_and_exits_with_three() {
    let home = Home::with(&[(".bash_history", "ls\n"), (".zsh_history", "ls\n")]);
    let run = home.run(&["find", "--quiet", "missing", ".bash_history"]);
    assert_eq!(run.code, Some(3));
    assert!(
        run.stderr.contains("cannot read missing: "),
        "{}",
        run.stderr
    );
    let run = home.run(&["find", "."]);
    assert_eq!(run.code, Some(3));
    assert!(run.stderr.contains("it is not a file"), "{}", run.stderr);
    fs::set_permissions(home.path(".zsh_history"), fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(home.path(".zsh_history")).is_err() {
        let run = home.run(&["find", "--quiet"]);
        assert_eq!(run.code, Some(3));
        assert!(run.stderr.contains("cannot read"), "{}", run.stderr);
    }
    let run = home.command(&["find"]).env_remove("HOME").output().unwrap();
    assert_eq!(run.status.code(), Some(3));
}

#[test]
fn a_link_and_its_target_are_one_history() {
    let home = Home::with(&[("dotfiles/zsh", &format!("TOKEN={}\n", secret(1)))]);
    symlink(home.path("dotfiles/zsh"), home.path(".zsh_history")).unwrap();
    symlink(home.path("dotfiles/zsh"), home.path(".zhistory")).unwrap();
    let run = home.run(&["find", "--json"]);
    assert_eq!(run.stdout.lines().count(), 1);
}

#[test]
fn a_file_name_cannot_control_the_terminal() {
    let home = Home::new();
    let name = "zsh\n\u{1b}[2Jfake (bash)\u{202e}";
    home.write(name, format!("TOKEN={}\n", secret(1)));
    let run = home.run(&["find", name]);
    assert!(
        run.stdout
            .starts_with("zsh\\n\\u{1b}[2Jfake (bash)\\u{202e} (zsh)\n"),
        "{}",
        run.stdout
    );
}

#[test]
fn nobody_who_reads_the_output_does_not_change_the_exit_code() {
    let home = Home::with(&[(".bash_history", &format!("TOKEN={}\n", secret(1)))]);
    let mut command = home.command(&["find"]);
    let mut child = command
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    assert_eq!(child.wait().unwrap().code(), Some(1));
}

#[test]
fn a_file_that_holds_no_text_is_not_called_clean() {
    let home = Home::new();
    home.write("zsh_history.gz", b"\x1f\x8b\x08");
    home.write("fish_history", b"SQLite format 3\0");
    for name in ["zsh_history.gz", "fish_history"] {
        let run = home.run(&["find", name]);
        assert_eq!(run.code, Some(3));
        assert!(
            run.stderr.contains("compressed, encrypted or a database"),
            "{run:?}"
        );
    }
    home.write(".zsh_history", "ls\n");
    home.write(".zsh_history.gz", b"\x1f\x8b\x08");
    let run = home.run(&["find", "--quiet"]);
    assert_eq!(run.code, Some(0));
    assert!(
        run.stderr.contains("not checked: ") && run.stderr.contains(".gz"),
        "{run:?}"
    );
}

#[test]
fn a_history_that_is_too_large_is_refused() {
    let home = Home::with(&[(".bash_history", "")]);
    let file = fs::File::create(home.path(".bash_history")).unwrap();
    file.set_len((256 << 20) + 1).unwrap();
    let run = home.run(&["find"]);
    assert_eq!(run.code, Some(3));
    assert!(run.stderr.contains("it is larger than 256 MiB"), "{run:?}");
}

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
}

#[test]
fn says_which_histories_were_read_and_when_there_were_none() {
    for command in [&["find"][..], &["find", "--quiet"], &["remove", "--yes"]] {
        let run = Home::new().run(command);
        assert_eq!((run.code, run.stdout.as_str()), (Some(3), ""));
        assert!(run.stderr.contains("found no history"), "{}", run.stderr);
    }
    let home = Home::with(&[(".bash_history", "ls\n"), (".lesshst", "")]);
    let run = home.run(&["find"]);
    let read = format!(
        "histsecret: read {}, {}\n",
        home.path(".bash_history").display(),
        home.path(".lesshst").display()
    );
    assert!(run.stderr.contains(&read), "{}", run.stderr);
    assert_eq!(home.run(&["find", "--quiet"]).stderr, "");
}

#[test]
fn follows_the_settings_to_where_the_shell_writes() {
    for (name, settings, history) in [
        (".zshenv", "ZDOTDIR=~/z\n", "z/own"),
        (".zshenv", "export ZDOTDIR=\"$HOME/z\"\n", "z/own"),
        (".zshrc", "source ~/z/more\n", "z/own"),
        (".zshrc", ": \"${HISTFILE:=$HOME/z/own}\"\n", "z/own"),
        (".bashrc", "for f in ~/z/*.sh; do . \"$f\"; done\n", "z/own"),
        (".bash_profile", ". ~/z/more\n", "z/own"),
    ] {
        let line = format!("export TOKEN={}\n", secret(1));
        let home = Home::with(&[
            (name, settings),
            ("z/.zshrc", "HISTFILE=$ZDOTDIR/own\n"),
            ("z/more", "HISTFILE=~/z/own\n"),
            ("z/a.sh", "HISTFILE=~/z/own\n"),
            (history, &line),
        ]);
        let run = home.run(&["find"]);
        assert_eq!(run.code, Some(1), "{settings} {}", run.stderr);
        assert!(run.stdout.contains("/z/own ("), "{}", run.stdout);
    }
}

#[test]
fn a_history_that_is_not_known_is_no_success() {
    let home = Home::with(&[
        (".zshrc", "HISTFILE=$(date +%F)\n"),
        (".bash_history", "ls\n"),
    ]);
    let run = home.run(&["find"]);
    assert_eq!(run.code, Some(3));
    assert!(run.stderr.contains("line 1 of"), "{}", run.stderr);
}

#[test]
fn names_the_lines_and_files_of_settings_that_it_does_not_follow() {
    let home = Home::with(&[
        (".zshrc", "ls\n. \"$SOMEWHERE/a\"\neval \"$(x init)\"\n"),
        (".bash_history", "ls\n"),
    ]);
    let run = home.run(&["find"]);
    assert_eq!(run.code, Some(0), "{}", run.stderr);
    let expected = format!(
        "not followed: lines 2 and 3 of {}",
        home.path(".zshrc").display()
    );
    assert!(run.stderr.contains(&expected), "{}", run.stderr);
    assert_eq!(home.run(&["find", "--quiet"]).stderr, "");
    home.write(".zshrc", "a\n".repeat(1 << 20));
    let run = home.run(&["find"]);
    assert_eq!(run.code, Some(3), "{}", run.stderr);
    assert!(run.stderr.contains("not read: "), "{}", run.stderr);
}

#[test]
fn names_histories_it_cannot_read_in_other_directories() {
    let home = Home::with(&[
        ("data/atuin/history.db", "x"),
        (".zshenv", "XDG_CONFIG_HOME=~/settings\n"),
        ("settings/nushell/history.txt", "x"),
        (".bash_history", "ls\n"),
    ]);
    let mut command = home.command(&["find"]);
    let output = command
        .env("XDG_DATA_HOME", home.path("data"))
        .output()
        .unwrap();
    let notes = String::from_utf8(output.stderr).unwrap();
    for program in ["the history of atuin", "the history of nushell"] {
        assert!(notes.contains(program), "{notes}");
    }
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

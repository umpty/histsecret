use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::process::Stdio;

use crate::common::{Home, secret};

const HISTORIES: [(&str, &str, &str); 10] = [
    (
        ".zsh_history",
        ": 1700000000:0;ls\\\\ \n: 1700000001:0;mysql -p<S> \\\n  shop\n: 1700000002:3;echo \u{c3}\n",
        ": 1700000000:0;ls\\\\ \n: 1700000002:3;echo \u{c3}\n",
    ),
    (
        ".bash_history",
        "ls\nmysql -p<S> shop\ncd\n#1700000000\nexport TOKEN=<S>\n#1700000001\ntop\n",
        "ls\ncd\n#1700000001\ntop\n",
    ),
    (
        ".local/share/fish/fish_history",
        "- cmd: ls\n  when: 1700000000\n- cmd: echo 'a\\\\b\\nc'; mysql -p<S>\n  when: 1700000001\n  paths:\n    - <S>\n- cmd: cd\n  when: 1700000002\n",
        "- cmd: ls\n  when: 1700000000\n- cmd: cd\n  when: 1700000002\n",
    ),
    (
        ".local/share/powershell/PSReadLine/ConsoleHost_history.txt",
        "ls\n$env:API_TOKEN = '<S>'`\n; ls\ncd\n",
        "ls\ncd\n",
    ),
    (
        ".psql_history",
        "select 1;\nalter user a\u{1}password '<S>';\nselect 2;\n",
        "select 1;\nselect 2;\n",
    ),
    (
        ".mysql_history",
        "_HiStOrY_V2_\nselect\\0401;\nALTER\\040USER\\040a\\040IDENTIFIED\\040BY\\040'<S>';\n",
        "_HiStOrY_V2_\nselect\\0401;\n",
    ),
    (
        ".rediscli_history",
        "get a\nAUTH <S>\nget b\n",
        "get a\nget b\n",
    ),
    (
        ".python_history",
        "1\ntoken = '<S>'\r\n + ''\n2\n",
        "1\n2\n",
    ),
    (".node_repl_history", "1\nconst token = '<S>'\r;\n2", "1\n2"),
    (
        ".lesshst",
        ".less-history-file:\n.search\n\"abc\n.shell\n\"curl -u a:<S> x\n",
        ".less-history-file:\n.search\n\"abc\n.shell\n",
    ),
];

#[test]
fn removes_the_command_from_every_format_and_nothing_else() {
    let home = Home::new();
    for (number, (name, before, _)) in HISTORIES.iter().enumerate() {
        home.write(name, before.replace("<S>", &secret(number)));
    }
    let run = home.run(&["remove", "--yes"]);
    for (name, _, after) in HISTORIES {
        assert_eq!(home.text(name), after, "{name}: {}", run.stderr);
    }
    assert!(
        run.stderr.contains("removed 11 commands in 10 histories"),
        "{}",
        run.stderr
    );
    let mut names: Vec<&str> = HISTORIES.iter().map(|(name, ..)| *name).collect();
    names.sort_unstable();
    assert_eq!(home.names(), names);
    assert_eq!(home.run(&["find", "--quiet"]).code, Some(0));
}

#[test]
fn masks_only_the_secret_in_every_format() {
    let home = Home::new();
    for (number, (name, before, _)) in HISTORIES.iter().enumerate() {
        home.write(name, before.replace("<S>", &secret(number)));
    }
    let run = home.run(&["remove", "--mask", "--yes"]);
    for (name, before, _) in HISTORIES {
        let expected = before.replace("    - <S>\n", "").replace("<S>", "REDACTED");
        assert_eq!(home.text(name), expected, "{name}: {}", run.stderr);
    }
    assert_eq!(home.run(&["find", "--quiet"]).code, Some(0));
}

#[test]
fn a_dry_run_lists_the_same_and_changes_nothing() {
    let line = format!("ls\nTOKEN={}\n", secret(1));
    let home = Home::with(&[(".bash_history", &line)]);
    let before = fs::metadata(home.path(".bash_history")).unwrap();
    let dry = home.run(&["remove", "--dry-run", "--json"]);
    assert_eq!(dry.code, Some(0));
    assert_eq!(home.text(".bash_history"), line);
    let after = fs::metadata(home.path(".bash_history")).unwrap();
    assert_eq!(
        (before.ino(), before.mtime_nsec()),
        (after.ino(), after.mtime_nsec())
    );
    let real = home.run(&["remove", "--yes", "--json"]);
    assert_eq!(dry.stdout.replace("would_remove", "removed"), real.stdout);
    assert_eq!(home.text(".bash_history"), "ls\n");
}

#[test]
fn a_secret_that_is_known_is_found_without_its_name() {
    let known = secret(1);
    let home = Home::with(&[
        (
            ".bash_history",
            &format!("export TOKEN={known}\necho {known} > x\n"),
        ),
        (".zsh_history", &format!("grep {known} log\nls\n")),
    ]);
    let run = home.run(&["remove", "--yes"]);
    assert_eq!(home.text(".bash_history"), "", "{}", run.stderr);
    assert_eq!(home.text(".zsh_history"), "ls\n");
}

/// The copy stands in a command that has another secret of its own.
#[test]
fn a_known_secret_is_found_beside_another_one() {
    let lines = "export DB_PASSWORD='hunter2-blue'\nmysql -uroot -pTr0ub4dor shop && ./deploy.sh hunter2-blue\n";
    let home = Home::with(&[(".bash_history", lines)]);
    for run in [home.run(&["find"]), home.run(&["find", "--json"])] {
        assert_eq!(run.code, Some(1));
        assert!(!run.stdout.contains("hunter2-blue"), "{}", run.stdout);
    }
    let run = home.run(&["remove", "--yes", "--mask"]);
    assert_eq!(run.code, Some(0), "{}", run.stderr);
    assert_eq!(
        home.text(".bash_history"),
        "export DB_PASSWORD='REDACTED'\nmysql -uroot -pREDACTED shop && ./deploy.sh REDACTED\n"
    );
}

/// A shorter one is also a word of its own, and only counts where a secret goes.
#[test]
fn a_short_known_secret_is_only_looked_for_in_places_for_one() {
    let lines = "mysql -pprod01 shop\ncd prod01\nexport PASSWORD=prod01\n";
    let home = Home::with(&[(".bash_history", lines)]);
    home.run(&["remove", "--yes"]);
    assert_eq!(home.text(".bash_history"), "cd prod01\n");
}

#[test]
fn a_known_secret_is_found_in_other_quotes() {
    let lines = "export DB_PASSWORD='kestrel-9blue'\n./a \"kestrel\"-9blue x\n./a kestrel\\-9blue\nls 'kestrel'\n";
    let home = Home::with(&[(".bash_history", lines)]);
    let run = home.run(&["remove", "--yes", "--mask"]);
    assert_eq!(run.code, Some(0), "{}", run.stderr);
    let expected = "export DB_PASSWORD='REDACTED'\n./a REDACTED x\n./a REDACTED\nls 'kestrel'\n";
    assert_eq!(home.text(".bash_history"), expected);
}

#[test]
fn masks_a_password_with_spaces_whole() {
    for (line, masked) in [
        (
            "echo \"wifi password: Tr0ub4 kestrel osprey\" >> notes",
            "echo \"wifi password: REDACTED\" >> notes",
        ),
        (
            "curl -d \"user=ada&password=Tr0ub4 kestrel osprey\" corp.io",
            "curl -d \"user=ada&password=REDACTED\" corp.io",
        ),
        (
            "ssh h 'echo \"passphrase = Tr0ub4 kestrel osprey\"'; grep osprey log",
            "ssh h 'echo \"passphrase = REDACTED\"'; grep REDACTED log",
        ),
    ] {
        let home = Home::with(&[(".bash_history", &format!("ls\n{line}\n"))]);
        let shown = home.run(&["find"]).stdout;
        let run = home.run(&["remove", "--yes", "--mask", "--possible"]);
        assert_eq!(run.code, Some(0), "{}", run.stderr);
        assert_eq!(home.text(".bash_history"), format!("ls\n{masked}\n"));
        for word in ["Tr0ub4", "kestrel", "osprey"] {
            assert!(!shown.contains(word), "{shown}");
        }
    }
}

/// bash without dates writes every line of a here document as a command.
#[test]
fn finds_the_lines_of_a_here_document() {
    let lines = "cat > a.yml <<E\nuser: ada\npassword: Tr0ub4dor\nE\n";
    let home = Home::with(&[(".bash_history", lines)]);
    let run = home.run(&["find"]);
    assert!(
        run.stdout.contains("3  password: ********\n"),
        "{}",
        run.stdout
    );
}

#[test]
fn what_is_possible_stays_unless_asked() {
    let home = Home::with(&[(".bash_history", "ls\nTr0ub4dor&3\n")]);
    let run = home.run(&["remove", "--yes"]);
    assert_eq!(run.code, Some(0));
    assert!(run.stderr.contains("nothing to remove"), "{}", run.stderr);
    assert!(
        run.stderr.contains("1 command has only possibly a secret"),
        "{}",
        run.stderr
    );
    let run = home.run(&["remove", "--yes", "--possible"]);
    assert!(
        run.stderr.contains("removed 1 command in 1 history"),
        "{}",
        run.stderr
    );
    assert_eq!(home.text(".bash_history"), "ls\n");
}

#[test]
fn asks_only_when_somebody_can_answer() {
    let line = format!("TOKEN={}\n", secret(1));
    let home = Home::with(&[(".bash_history", &line)]);
    let run = home.run(&["remove"]);
    assert_eq!(run.code, Some(2));
    assert!(run.stderr.contains("Add --yes"), "{}", run.stderr);
    let run = home.run(&["remove", "--yes", "-"]);
    assert_eq!(run.code, Some(2));
    assert_eq!(home.text(".bash_history"), line);
}

#[test]
fn a_link_stays_a_link_and_the_mode_stays() {
    let home = Home::with(&[("dotfiles/history", &format!("TOKEN={}\nls\n", secret(1)))]);
    fs::set_permissions(
        home.path("dotfiles/history"),
        fs::Permissions::from_mode(0o640),
    )
    .unwrap();
    symlink("dotfiles/history", home.path(".zsh_history")).unwrap();
    fs::create_dir(home.path("dotfiles/.git")).unwrap();
    let run = home.run(&["remove", "--yes"]);
    assert!(home.path(".zsh_history").is_symlink());
    assert_eq!(home.text("dotfiles/history"), "ls\n");
    let mode = fs::metadata(home.path("dotfiles/history")).unwrap().mode();
    assert_eq!(mode & 0o777, 0o640);
    assert!(
        run.stderr.contains("is in a Git repository"),
        "{}",
        run.stderr
    );
}

#[test]
fn refuses_what_would_not_help_and_says_so_in_a_dry_run() {
    let line = format!("TOKEN={}\n", secret(1));
    for (prepare, reason) in [
        (
            (|home| fs::hard_link(home.path(".bash_history"), home.path("other")).unwrap())
                as fn(&Home),
            "it has 2 names",
        ),
        (
            |home| {
                let mode = fs::Permissions::from_mode(0o400);
                fs::set_permissions(home.path(".bash_history"), mode).unwrap();
            },
            "it is marked as read-only",
        ),
    ] {
        let home = Home::with(&[(".bash_history", &line)]);
        prepare(&home);
        for arguments in [["remove", "--dry-run"], ["remove", "--yes"]] {
            let run = home.run(&arguments);
            assert_eq!(run.code, Some(1), "{}", run.stderr);
            assert_eq!(run.stderr.matches(reason).count(), 1, "{}", run.stderr);
            assert_eq!(home.text(".bash_history"), line);
        }
    }
}

#[test]
fn removes_what_a_killed_run_left_behind() {
    let home = Home::with(&[
        (".zsh_history", "ls\n"),
        (".zsh_history.histsecret-new", "l"),
    ]);
    let run = home.run(&["find"]);
    assert!(run.stderr.contains("in 1 history"), "{run:?}");
    let run = home.run(&["remove", "--yes"]);
    assert_eq!(run.code, Some(0), "{}", run.stderr);
    assert_eq!(home.names(), [".zsh_history"]);
}

#[test]
fn waits_for_the_lock_of_zsh_and_leaves_none() {
    let home = Home::with(&[(".zsh_history", &format!("TOKEN={}\nls\n", secret(1)))]);
    symlink("/pid-1/host-x", home.path(".zsh_history.LOCK")).unwrap();
    let mut command = home.command(&["remove", "--yes"]);
    let mut child = command
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert!(child.try_wait().unwrap().is_none());
    assert!(home.text(".zsh_history").contains(&secret(1)));
    fs::remove_file(home.path(".zsh_history.LOCK")).unwrap();
    child.wait().unwrap();
    assert_eq!(home.text(".zsh_history"), "ls\n");
    assert_eq!(home.names(), [".zsh_history"]);
}

/// The lock of a shell that is gone is taken over at once, and that another one
/// is waited for is said.
#[test]
fn does_not_wait_in_silence_for_a_lock_of_zsh() {
    use std::process::Command;
    use std::time::{Duration, Instant};

    let output = Command::new("uname").arg("-n").output().unwrap();
    let host = String::from_utf8(output.stdout).unwrap();
    let mut gone = Command::new("true").spawn().unwrap();
    gone.wait().unwrap();
    for (id, waits) in [(gone.id(), false), (std::process::id(), true)] {
        let home = Home::with(&[(".zsh_history", &format!("TOKEN={}\nls\n", secret(1)))]);
        let lock = home.path(".zsh_history.LOCK");
        symlink(format!("/pid-{id}/host-{}", host.trim()), &lock).unwrap();
        let start = Instant::now();
        std::thread::scope(|scope| {
            if waits {
                scope.spawn(|| {
                    std::thread::sleep(Duration::from_secs(3));
                    fs::remove_file(&lock).unwrap();
                });
            }
            let run = home.run(&["remove", "--yes"]);
            assert_eq!(run.stderr.contains("waiting, because"), waits, "{run:?}");
        });
        assert_eq!(start.elapsed() > Duration::from_secs(2), waits);
        assert_eq!(home.text(".zsh_history"), "ls\n");
    }
}

/// A run that is killed at any moment leaves the old or the new history, and a
/// secret nowhere else.
#[test]
fn a_killed_run_leaves_one_whole_version() {
    let old = format!("ls\nTOKEN={}\ncd\n", secret(1));
    let mut versions = [0, 0];
    for step in 0..60 {
        let home = Home::with(&[(".bash_history", &old)]);
        let mut command = home.command(&["remove", "--yes"]);
        let mut child = command
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(std::time::Duration::from_micros(step * 400));
        child.kill().unwrap();
        child.wait().unwrap();
        let left = home.text(".bash_history");
        assert!(left == old || left == "ls\ncd\n", "{left}");
        versions[usize::from(left != old)] += 1;
        for name in home.names().iter().filter(|name| *name != ".bash_history") {
            assert!(!home.text(name).contains(&secret(1)), "{name}");
        }
        home.run(&["remove", "--yes"]);
        assert_eq!(home.names(), [".bash_history"], "{versions:?}");
        assert_eq!(home.text(".bash_history"), "ls\ncd\n");
    }
}

#[test]
fn masks_a_password_that_is_also_a_name() {
    let home = Home::with(&[(".bash_history", "mysql -uroot -proot shop\n")]);
    let run = home.run(&["remove", "--yes", "--possible", "--mask"]);
    assert_eq!(
        home.text(".bash_history"),
        "mysql -uroot -pREDACTED shop\n",
        "{run:?}"
    );
}

/// A named file that a program is writing is not treated as an old copy.
#[test]
fn a_named_history_is_known_as_the_one_in_use() {
    let home = Home::with(&[(".zsh_history", "ls\n"), ("dotfiles/x", "")]);
    symlink(home.path(".zsh_history"), home.path("same")).unwrap();
    let by_name = home.run(&["find", "same", "--program", "zsh"]).stderr;
    let by_itself = home.run(&["find"]).stderr;
    let note = "commands that zsh has not saved yet";
    assert_eq!(by_name.contains(note), by_itself.contains(note));
}

/// Another program writes the command back as soon as it is gone. That it can
/// come too late for one run is why there are several.
#[test]
fn a_command_that_came_back_is_not_called_removed() {
    use std::io::Write;
    use std::sync::atomic::{AtomicBool, Ordering};

    let line = format!("TOKEN={}\n", secret(1));
    let was_told = (0..50).any(|_| {
        let home = Home::with(&[(".bash_history", &line)]);
        let path = home.path(".bash_history");
        let before = fs::metadata(&path).unwrap().ino();
        let is_over = AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                while !is_over.load(Ordering::Relaxed) {
                    if fs::metadata(&path).is_ok_and(|now| now.ino() != before) {
                        let file = fs::OpenOptions::new().append(true).open(&path);
                        file.unwrap().write_all(line.as_bytes()).unwrap();
                        break;
                    }
                }
            });
            let run = home.run(&["remove", "--yes"]);
            is_over.store(true, Ordering::Relaxed);
            let is_told = run.stderr.contains("has the removed commands again");
            assert_eq!(run.code, Some(i32::from(is_told)), "{run:?}");
            is_told
        })
    });
    assert!(was_told);
}

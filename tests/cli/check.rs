use crate::common::{Home, secret};

#[test]
fn says_what_kind_of_secret_a_command_has_and_not_which() {
    let home = Home::new();
    let command = format!("mysql -p{} shop", secret(1));
    let run = home.run_with_input(&["check"], command.as_bytes());
    assert_eq!((run.code, run.stdout.as_str()), (Some(1), ""));
    assert_eq!(
        run.stderr,
        "histsecret: secret in this command: MySQL password\n"
    );
    let run = home.run_with_input(&["check", "--quiet"], command.as_bytes());
    assert_eq!((run.code, run.stderr.as_str()), (Some(1), ""));
}

#[test]
fn a_command_without_a_certain_secret_passes() {
    let home = Home::new();
    for command in ["", "ls -la", "mysql -p shop", "Tr0ub4dor&3", "\u{0}\u{1}"] {
        let run = home.run_with_input(&["check"], command.as_bytes());
        assert_eq!((run.code, run.stderr.as_str()), (Some(0), ""), "{command}");
    }
}

#[test]
fn reads_the_command_in_the_language_of_the_program() {
    let home = Home::new();
    for (program, command) in [
        ("fish", "set -x API_TOKEN <S>"),
        ("powershell", "$env:API_TOKEN = '<S>'"),
        ("psql", "alter role a password '<S>'"),
        ("redis", "AUTH <S>"),
        ("python", "token = '<S>'"),
    ] {
        let command = command.replace("<S>", &secret(2));
        let run = home.run_with_input(&["check", "--program", program], command.as_bytes());
        assert_eq!(run.code, Some(1), "{program}");
    }
}

#[test]
fn guard_prints_settings_that_call_check() {
    let home = Home::new();
    for shell in ["bash", "zsh", "fish", "powershell"] {
        let run = home.run(&["guard", shell]);
        assert_eq!((run.code, run.stderr.as_str()), (Some(0), ""));
        let call = format!("histsecret check --program {shell}");
        assert!(run.stdout.contains(&call), "{}", run.stdout);
    }
}

/// How the guard of bash asks about several commands at once.
#[test]
fn numbers_the_commands_of_a_list_and_takes_them_out_of_the_file() {
    let command = format!("mysql -p{} shop", secret(1));
    let other = format!("export TOKEN={}", secret(2));
    let list =
        format!("    7  \u{1f}ls\n    8  \u{1f}{command}\n    9  \u{1f}cd\n   10  \u{1f}{other}\n");
    let saved = format!(
        "#1700000000\n{command}\n#1700000001\nls\n#1700000002\n{command}\n#1700000003\ntop\n"
    );
    let home = Home::with(&[(".bash_history", &saved)]);
    let numbered = ["check", "--numbered"];
    let run = home.run_with_input(&numbered, list.as_bytes());
    assert_eq!((run.code, run.stdout.as_str()), (Some(1), "10\n8\n"));
    assert_eq!(
        run.stderr,
        "histsecret: secret in these commands: MySQL password, Secret with a name\n"
    );
    let saved_in = [&numbered[..], &["--quiet", "--saved-in", ".bash_history"]].concat();
    let run = home.run_with_input(&saved_in, list.as_bytes());
    assert_eq!((run.code, run.stdout.as_str()), (Some(1), "10\n8 saved\n"));
    assert_eq!(
        (run.stderr.as_str(), home.text(".bash_history")),
        ("", saved.clone())
    );
    let run = home.run_with_input(&[&saved_in[..], &["--remove"]].concat(), list.as_bytes());
    assert_eq!((run.code, run.stderr.as_str()), (Some(1), ""));
    let newest = format!("#1700000002\n{command}\n");
    assert_eq!(home.text(".bash_history"), saved.replace(&newest, ""));
    let run = home.run_with_input(&numbered, b"    7  \x1fls\n");
    assert_eq!((run.code, run.stdout.as_str()), (Some(0), ""));
}

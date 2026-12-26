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

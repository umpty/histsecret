use crate::common::Home;

#[test]
fn prints_the_version() {
    let run = Home::new().run(&["--version"]);
    assert_eq!(
        run.stdout,
        format!("histsecret {}\n", env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(run.code, Some(0));
}

#[test]
fn help_describes_every_option() {
    let home = Home::new();
    for (name, arguments) in [
        ("program", &["--help"][..]),
        ("find", &["find", "--help"]),
        ("remove", &["remove", "--help"]),
        ("check", &["check", "--help"]),
        ("guard", &["guard", "--help"]),
    ] {
        let mut command = home.command(arguments);
        let output = command.env("COLUMNS", "80").output().unwrap();
        assert_eq!(output.status.code(), Some(0));
        insta::assert_snapshot!(name, String::from_utf8(output.stdout).unwrap());
    }
}

#[test]
fn prints_completions_and_manual_pages() {
    let home = Home::new();
    for (arguments, expected) in [
        (&["completions", "bash"][..], "--json"),
        (&["completions", "zsh"], "--json"),
        (&["completions", "fish"], "json"),
        (&["man"], "histsecret"),
        (&["man", "find"], "\\-\\-json"),
        (&["man", "remove"], "\\-\\-mask"),
        (&["man", "check"], "\\-\\-program"),
        (&["man", "guard"], "guard fish"),
    ] {
        let run = home.run(arguments);
        assert_eq!((run.code, run.stderr.as_str()), (Some(0), ""));
        assert!(
            run.stdout.contains(expected),
            "{arguments:?}: {}",
            run.stdout
        );
    }
}

#[test]
fn wrong_usage_says_what_and_shows_the_usage() {
    let home = Home::new();
    for (arguments, expected) in [
        (&["--nope"][..], "--nope"),
        (&[], "Usage: histsecret"),
        (&["fnd"], "find"),
        (&["find", "--program", "cobol", "x"], "cobol"),
        (&["find", "--program", "zsh"], "FILE"),
    ] {
        let run = home.run(arguments);
        assert_eq!(
            (run.code, run.stdout.as_str()),
            (Some(2), ""),
            "{arguments:?}"
        );
        assert!(
            run.stderr.contains(expected),
            "{arguments:?}: {}",
            run.stderr
        );
        assert!(run.stderr.contains("Usage: "), "{}", run.stderr);
    }
}

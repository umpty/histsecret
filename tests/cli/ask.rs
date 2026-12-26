use std::io::Write;
use std::process::Stdio;

use crate::common::{Home, secret};

/// Runs the program in a terminal, which `script` makes, and types an answer.
fn answer(home: &Home, answer: &str) -> String {
    let program = env!("CARGO_BIN_EXE_histsecret");
    let mut script = home.around("script");
    if cfg!(target_os = "macos") {
        script.args(["-q", "/dev/null", program, "remove"]);
    } else {
        script.args(["-qec", &format!("'{program}' remove"), "/dev/null"]);
    }
    let mut child = script
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut keyboard = child.stdin.take().unwrap();
    keyboard.write_all(answer.as_bytes()).unwrap();
    let output = child.wait_with_output().unwrap();
    drop(keyboard);
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn removes_only_after_a_yes() {
    let line = format!("TOKEN={}\nls\n", secret(1));
    for (typed, left) in [("n\r", line.as_str()), ("\r", &line), ("y\r", "ls\n")] {
        let home = Home::with(&[(".bash_history", &line)]);
        let shown = answer(&home, typed);
        assert!(shown.contains("Remove 1 command? [y/N]"), "{shown}");
        assert!(shown.contains("TOKEN=********"), "{shown}");
        assert_eq!(home.text(".bash_history"), left, "{shown}");
        assert_eq!(
            shown.contains("nothing was changed"),
            left == line,
            "{shown}"
        );
    }
}

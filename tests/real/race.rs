//! Shells that append to a history while it is being replaced lose nothing.

use std::process::{Child, Stdio};

use crate::common::{Home, secret};
use crate::has;
use crate::terminal::once;

const SHELLS: usize = 4;
const COMMANDS: usize = 80;

fn writers(home: &Home, program: &str) -> Vec<Child> {
    (0..SHELLS)
        .map(|shell| {
            let script = match program {
                "bash" => format!(
                    "HISTFILE=~/.bash_history; set -o history; for ((n = 0; n < {COMMANDS}; n++)); do \
                     history -s \"echo line-{shell}-$n.\"; history -a; sleep 0.01; done"
                ),
                _ => format!(
                    "HISTFILE=~/.zsh_history HISTSIZE=100000 SAVEHIST=100000; \
                     for ((n = 0; n < {COMMANDS}; n++)); do \
                     print -s \"echo line-{shell}-$n.\"; fc -AI; sleep 0.01; done"
                ),
            };
            let arguments: &[&str] = match program {
                "bash" => &["--norc", "-c", &script],
                _ => &["-f", "-i", "-c", &script],
            };
            once(home, program, arguments)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .expect("the shell starts")
        })
        .collect()
}

#[test]
fn nothing_that_shells_append_meanwhile_is_lost() {
    for (program, history) in [("bash", ".bash_history"), ("zsh", ".zsh_history")] {
        if !has(program) {
            continue;
        }
        let home = Home::with(&[(history, "echo start\n")]);
        let mut shells = writers(&home, program);
        let mut rounds = 0;
        while shells
            .iter_mut()
            .any(|shell| shell.try_wait().expect("it is ours").is_none())
        {
            let mut content = home.read(history);
            let line = format!("export DB_PASSWORD={}\n", secret(rounds));
            content.clear();
            content.extend_from_slice(line.as_bytes());
            append(&home, history, &content);
            let run = home.run(&["remove", "--yes", "--quiet"]);
            assert!(!run.stderr.contains("cannot"), "{run:?}");
            rounds += 1;
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
        let run = home.run(&["remove", "--yes", "--quiet"]);
        assert!(!run.stderr.contains("cannot"), "{run:?}");
        let content = home.text(history);
        assert!(rounds > 1, "the shells were too fast to meet them");
        assert!(!content.contains("DB_PASSWORD"), "{content}");
        for shell in 0..SHELLS {
            for number in 0..COMMANDS {
                let line = format!("line-{shell}-{number}.");
                assert_eq!(
                    content.matches(&line).count(),
                    1,
                    "{program} {line} after {rounds} rounds"
                );
            }
        }
    }
}

fn append(home: &Home, name: &str, content: &[u8]) {
    use std::io::Write;
    let file = std::fs::OpenOptions::new()
        .append(true)
        .open(home.path(name));
    file.and_then(|mut file| file.write_all(content))
        .expect("the line is added");
}

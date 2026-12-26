use std::io::{Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::common::Home;

const PATIENCE: Duration = Duration::from_secs(60);

/// A program in a terminal of its own, which `script` makes.
pub(crate) struct Terminal {
    child: Child,
    input: Arc<Mutex<ChildStdin>>,
    shown: Arc<Mutex<Vec<u8>>>,
    count: usize,
    /// A command that prints `ready-N` without having it in its own text.
    marker: fn(usize) -> String,
}

pub(crate) fn shell_marker(number: usize) -> String {
    format!("echo rea''dy-{number}")
}

impl Terminal {
    pub(crate) fn open(home: &Home, command: &str, marker: fn(usize) -> String) -> Self {
        let mut script = home.around("script");
        let command = &format!("stty rows 40 cols 150; {command}");
        if cfg!(target_os = "macos") {
            script.args(["-q", "/dev/null", "sh", "-c", command]);
        } else {
            script.args(["-qec", command, "/dev/null"]);
        }
        let mut child = script
            .env("TERM", "xterm")
            .env("LANG", "C.UTF-8")
            .env("SQLITE_HISTORY", home.path(".sqlite_history"))
            .env("PSQL_HISTORY", home.path(".psql_history"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("script starts");
        let shown = Arc::new(Mutex::new(Vec::new()));
        let mut output = child.stdout.take().expect("the output is a pipe");
        let sink = Arc::clone(&shown);
        let input = child.stdin.take().expect("the input is a pipe");
        let input = Arc::new(Mutex::new(input));
        let keyboard = Arc::clone(&input);
        std::thread::spawn(move || {
            let mut buffer = [0; 4096];
            while let Ok(length @ 1..) = output.read(&mut buffer) {
                answer(&buffer[..length], &keyboard);
                sink.lock()
                    .expect("no reader panics")
                    .extend_from_slice(&buffer[..length]);
            }
        });
        let mut terminal = Self {
            child,
            input,
            shown,
            count: 0,
            marker,
        };
        terminal.settle();
        terminal
    }

    /// Enters a line and waits until the program has done it.
    pub(crate) fn enter(&mut self, line: &str) {
        self.send(line);
        self.settle();
    }

    pub(crate) fn send(&self, line: &str) {
        let mut input = self.input.lock().expect("no writer panics");
        for part in line.split_inclusive('\n') {
            let part = part.replace('\n', "\r");
            input
                .write_all(part.as_bytes())
                .expect("the terminal reads");
        }
        input.write_all(b"\r").expect("the terminal reads");
        input.flush().expect("the terminal reads");
    }

    /// Asks again after a while, because a program that is just starting can
    /// throw away what was typed.
    fn settle(&mut self) {
        const AGAIN: Duration = Duration::from_secs(8);
        self.count += 1;
        let line = (self.marker)(self.count);
        let expected = format!("ready-{}", self.count);
        let start = Instant::now();
        while start.elapsed() < PATIENCE {
            self.send(&line);
            let asked = Instant::now();
            while asked.elapsed() < AGAIN {
                if self.shown().contains(&expected) {
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        panic!("no {expected} in {}", self.shown());
    }

    pub(crate) fn shown(&self) -> String {
        String::from_utf8_lossy(&self.shown.lock().expect("no reader panics")).into_owned()
    }

    pub(crate) fn close(mut self, command: &str) {
        self.send(command);
        let start = Instant::now();
        while self.child.try_wait().expect("the child is ours").is_none() {
            assert!(start.elapsed() < PATIENCE, "still open: {}", self.shown());
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Runs a program once with this home directory.
pub(crate) fn once(home: &Home, program: &str, arguments: &[&str]) -> Command {
    let mut command = home.around(program);
    command
        .args(arguments)
        .env("LANG", "C.UTF-8")
        .env("TERM", "dumb")
        .stdin(Stdio::null());
    command
}

pub(crate) fn directory_of(program: &str) -> String {
    Path::new(program)
        .parent()
        .expect("a directory")
        .display()
        .to_string()
}

/// Tells a program what it asks its terminal: where the cursor is, and what
/// kind of terminal it is.
fn answer(shown: &[u8], keyboard: &Mutex<ChildStdin>) {
    for (question, reply) in [
        (&b"\x1b[6n"[..], &b"\x1b[1;1R"[..]),
        (b"\x1b[0c", b"\x1b[?62c"),
        (b"\x1b[c", b"\x1b[?62c"),
    ] {
        for _ in shown
            .windows(question.len())
            .filter(|part| *part == question)
        {
            let _ = keyboard.lock().expect("no writer panics").write_all(reply);
        }
    }
}

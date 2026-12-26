//! Programs that are open now and hold a history in memory.

#[cfg(target_os = "macos")]
use std::process::{Command, Stdio};

use crate::program::Program;

/// The programs with a history that this user has open in a terminal, each as
/// often as it is open. Empty when the system does not tell.
pub fn open_programs() -> Vec<Program> {
    let user = rustix::process::geteuid().as_raw();
    list()
        .iter()
        .filter_map(|process| recognize(process, user))
        .collect()
}

#[derive(Debug)]
struct Process {
    user: u32,
    has_terminal: bool,
    arguments: Vec<String>,
}

fn recognize(process: &Process, user: u32) -> Option<Program> {
    if process.user != user || !process.has_terminal {
        return None;
    }
    let (name, arguments) = process.arguments.split_first()?;
    let name = name.rsplit('/').next()?.trim_start_matches('-');
    let program = match name {
        "bash" => Program::Bash,
        "zsh" => Program::Zsh,
        "fish" => Program::Fish,
        "pwsh" => Program::PowerShell,
        "psql" => Program::Psql,
        "mysql" => Program::Mysql,
        "mariadb" => Program::Mariadb,
        "sqlite3" => Program::Sqlite,
        "redis-cli" | "valkey-cli" => Program::Redis,
        "node" => Program::Node,
        "less" => Program::Less,
        _ if name.starts_with("python") || name == "Python" => Program::Python,
        _ => return None,
    };
    let runs_a_script = arguments.iter().any(|argument| {
        !argument.starts_with('-')
            || ["-c", "-m", "-e", "-p", "--eval", "--print"].contains(&argument.as_str())
    });
    let takes_scripts = matches!(
        program,
        Program::Bash
            | Program::Zsh
            | Program::Fish
            | Program::PowerShell
            | Program::Python
            | Program::Node
    );
    (!(takes_scripts && runs_a_script)).then_some(program)
}

#[cfg(target_os = "linux")]
fn list() -> Vec<Process> {
    use std::fs;
    use std::os::unix::fs::MetadataExt;

    let read = |entry: fs::DirEntry| {
        entry.file_name().to_str()?.parse::<u32>().ok()?;
        let directory = entry.path();
        let stat = fs::read(directory.join("stat")).ok()?;
        let after_name = stat.iter().rposition(|byte| *byte == b')')?;
        let terminal = stat[after_name + 1..]
            .trim_ascii()
            .split(|byte| *byte == b' ')
            .nth(4)?;
        let arguments = fs::read(directory.join("cmdline")).ok()?;
        Some(Process {
            user: entry.metadata().ok()?.uid(),
            has_terminal: terminal != b"0",
            arguments: arguments
                .split(|byte| *byte == 0)
                .map(|argument| String::from_utf8_lossy(argument).into_owned())
                .filter(|argument| !argument.is_empty())
                .collect(),
        })
    };
    let entries = fs::read_dir("/proc").into_iter().flatten().flatten();
    entries.filter_map(read).collect()
}

#[cfg(target_os = "macos")]
fn list() -> Vec<Process> {
    let output = Command::new("/bin/ps")
        .args(["-axww", "-o", "uid=,tty=,args="])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output();
    let output = output.map_or_default(|output| output.stdout);
    String::from_utf8_lossy(&output)
        .lines()
        .filter_map(parse)
        .collect()
}

#[cfg(target_os = "macos")]
fn parse(line: &str) -> Option<Process> {
    let mut words = line.split_ascii_whitespace();
    Some(Process {
        user: words.next()?.parse().ok()?,
        has_terminal: !words.next()?.starts_with('?'),
        arguments: words.map(ToOwned::to_owned).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_only_what_a_person_has_open() {
        let of = |arguments: &str, user, has_terminal| {
            let arguments = arguments.split(' ').map(ToOwned::to_owned).collect();
            recognize(
                &Process {
                    user,
                    has_terminal,
                    arguments,
                },
                501,
            )
        };
        assert_eq!(of("-zsh", 501, true), Some(Program::Zsh));
        assert_eq!(of("/bin/bash -l", 501, true), Some(Program::Bash));
        assert_eq!(
            of("/usr/bin/python3.13 -q", 501, true),
            Some(Program::Python)
        );
        assert_eq!(of("psql -U app shop", 501, true), Some(Program::Psql));
        assert_eq!(of("bash deploy.sh", 501, true), None);
        assert_eq!(of("node server.js", 501, true), None);
        assert_eq!(of("python3 -m http.server", 501, true), None);
        assert_eq!(of("zsh", 0, true), None);
        assert_eq!(of("zsh", 501, false), None);
        assert_eq!(of("vim .bashrc", 501, true), None);
    }
}

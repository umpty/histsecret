//! Measures the budgets of `docs/brief.md` and fails when one is exceeded.
#![forbid(unsafe_code)]

use std::fmt::Write as _;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

const BINARY: &str = env!("CARGO_BIN_EXE_histsecret");
const COMMANDS: usize = 100_000;
const CHECKS: usize = 200;
const ROUNDS: usize = 9;
const MAX_CHECK: Duration = Duration::from_millis(50);
const MAX_FIND: Duration = Duration::from_secs(1);
const MAX_RESIDENT_MIB: u64 = 150;

fn main() -> ExitCode {
    match measure() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) | Err(_) => ExitCode::FAILURE,
    }
}

/// Returns whether every budget is met.
fn measure() -> io::Result<bool> {
    let mut out = io::stdout().lock();
    let history = history()?;
    let mut checks: Vec<Duration> = (0..CHECKS)
        .map(|_| time(&["check"], b"docker run --rm -it -p 8080:80 nginx"))
        .collect();
    checks.sort();
    let check = checks[CHECKS * 99 / 100];
    writeln!(
        out,
        "check: median {:?}, 99th percentile {check:?}",
        checks[CHECKS / 2]
    )?;
    let name = history.display().to_string();
    let mut finds: Vec<Duration> = (0..ROUNDS)
        .map(|_| time(&["find", "--quiet", &name], b""))
        .collect();
    finds.sort();
    let find = finds[ROUNDS / 2];
    writeln!(
        out,
        "find in {COMMANDS} commands of {} KiB: median {find:?}, {:?} to {:?}",
        fs::metadata(&history)?.len() >> 10,
        finds[0],
        finds[ROUNDS - 1]
    )?;
    let resident = resident_mib(&name);
    writeln!(out, "resident memory of that: {resident:?} MiB")?;
    let is_within =
        check < MAX_CHECK && find < MAX_FIND && resident.is_some_and(|mib| mib < MAX_RESIDENT_MIB);
    writeln!(
        out,
        "{}",
        if is_within {
            "within budget"
        } else {
            "OVER BUDGET"
        }
    )?;
    Ok(is_within)
}

fn command(arguments: &[&str]) -> Command {
    let mut command = Command::new(BINARY);
    command
        .args(arguments)
        .env_clear()
        .env("HOME", env!("CARGO_TARGET_TMPDIR"));
    command
}

fn time(arguments: &[&str], input: &[u8]) -> Duration {
    let start = Instant::now();
    let mut child = command(arguments)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("the program starts");
    let mut stdin = child.stdin.take().expect("the input is a pipe");
    let _ = stdin.write_all(input);
    drop(stdin);
    child.wait().expect("the program ends");
    start.elapsed()
}

fn resident_mib(name: &str) -> Option<u64> {
    let (option, unit) = if cfg!(target_os = "macos") {
        ("-l", 1 << 20)
    } else {
        ("-v", 1 << 10)
    };
    let output = Command::new("/usr/bin/time")
        .args([option, BINARY, "find", "--quiet", name])
        .env("HOME", env!("CARGO_TARGET_TMPDIR"))
        .stdout(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&output.stderr).into_owned();
    let line = text
        .lines()
        .find(|line| line.to_lowercase().contains("maximum resident set size"))?;
    let number: u64 = line
        .split(|byte: char| !byte.is_ascii_digit())
        .find(|part| !part.is_empty())?
        .parse()
        .ok()?;
    Some(number / unit)
}

/// Commands of many kinds, one in a thousand with a secret.
fn history() -> io::Result<PathBuf> {
    const KINDS: [&str; 12] = [
        "ls -la /var/log/app-{n}",
        "git commit -m 'Fix the token refresh of client {n}'",
        "cd ~/work/project-{n} && make -j8 test",
        "docker run --rm -it -p {n}:80 -v $PWD:/app nginx:1.27 sh",
        "kubectl -n web-{n} get pods -o wide | grep -v Running",
        "curl -sS -H \"Authorization: Bearer $TOKEN\" https://api.corp.io/v1/items/{n} | jq .",
        "ssh -i ~/.ssh/id_ed25519 deploy@10.0.3.{n} 'systemctl status app'",
        "for f in *.log; do gzip -9 \"$f\"; done # {n}",
        "psql -h db -U app -c 'select * from users where id = {n}'",
        "git checkout 4f2a9c1e8b7d6a5f4e3d2c1b0a9988776655{n}",
        "find . -name '*.rs' -newer Cargo.toml -exec grep -l 'fn main{n}' {} +",
        "export API_URL=https://corp.io/{n} PASSWORD_FILE=/run/secrets/{n}",
    ];
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("zsh_history");
    let mut content = String::new();
    for number in 0..COMMANDS {
        let command = if number % 1000 == 7 {
            format!("mysql -uroot -pTr0ub4dor{number} shop")
        } else {
            KINDS[number % KINDS.len()].replace("{n}", &number.to_string())
        };
        let _ = writeln!(content, ": {}:0;{command}", 1_700_000_000 + number);
    }
    fs::write(&path, content)?;
    Ok(path)
}

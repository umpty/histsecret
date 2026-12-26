//! Writes what was found, as text for people or JSON for programs.

use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;

use jiff::Timestamp;
use jiff::tz::TimeZone;
use serde::Serialize;

use crate::history::{History, Suspect};
use crate::mask::masked;
use crate::problem::escape;

/// One command as a line of JSON.
#[derive(Serialize)]
struct Line<'a> {
    file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    file_hex: Option<String>,
    program: &'static str,
    #[serde(rename = "line")]
    number: usize,
    time: Option<String>,
    certain: bool,
    command: String,
    secrets: Vec<Secret<'a>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    action: Option<&'static str>,
}

#[derive(Serialize)]
struct Secret<'a> {
    kind: &'a str,
    title: &'a str,
    certain: bool,
    replace: &'a str,
}

/// Writes the suspects of one history, one JSON object on each line. `action`
/// is what was or would be done with them.
pub fn json(
    out: &mut impl Write,
    history: &History,
    suspects: &[&Suspect],
    action: Option<&'static str>,
) -> io::Result<()> {
    let path = history.path.as_os_str().as_bytes();
    for suspect in suspects {
        let line = Line {
            file: String::from_utf8_lossy(path).into_owned(),
            file_hex: std::str::from_utf8(path).is_err().then(|| hex(path)),
            program: history.program.name(),
            number: history.line(suspect),
            time: time(history, suspect).map(|time| time.to_string()),
            certain: suspect.is_certain(),
            command: masked(&suspect.text.bytes, &suspect.secrets),
            secrets: suspect
                .secrets
                .iter()
                .map(|secret| Secret {
                    kind: secret.kind.id,
                    title: secret.kind.title,
                    certain: secret.is_certain,
                    replace: secret.kind.replace,
                })
                .collect(),
            action,
        };
        serde_json::to_writer(&mut *out, &line)?;
        out.write_all(b"\n")?;
    }
    Ok(())
}

/// Writes the suspects of one history under its name.
pub fn text(
    out: &mut impl Write,
    history: &History,
    suspects: &[&Suspect],
    zone: &TimeZone,
) -> io::Result<()> {
    writeln!(out, "{} ({})", escape(&history.path), history.program)?;
    let has_dates = suspects
        .iter()
        .any(|suspect| time(history, suspect).is_some());
    for suspect in suspects {
        write!(out, "{:>7}  ", history.line(suspect))?;
        if has_dates {
            let date = time(history, suspect).map(|time| {
                time.to_zoned_datetime(zone.clone())
                    .strftime("%Y-%m-%d")
                    .to_string()
            });
            write!(out, "{:<10}  ", date.unwrap_or_default())?;
        }
        writeln!(out, "{}", masked(&suspect.text.bytes, &suspect.secrets))?;
    }
    Ok(())
}

/// Writes where each kind of secret is replaced.
pub fn replacements(out: &mut impl Write, suspects: &[&Suspect]) -> io::Result<()> {
    let mut lines: Vec<(&str, &str)> = suspects
        .iter()
        .flat_map(|suspect| &suspect.secrets)
        .map(|secret| (secret.kind.title, secret.kind.replace))
        .collect();
    lines.sort_unstable();
    lines.dedup();
    let width = lines
        .iter()
        .map(|(title, _)| title.len())
        .max()
        .unwrap_or(0);
    for (title, replace) in lines {
        writeln!(out, "  {title:<width$}  {replace}")?;
    }
    Ok(())
}

fn time(history: &History, suspect: &Suspect) -> Option<Timestamp> {
    let seconds = history.entries[suspect.entry]
        .time
        .filter(|seconds| *seconds > 0)?;
    Timestamp::from_second(seconds).ok()
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

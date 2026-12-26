//! The commands on the standard output.

use std::io::{self, BufWriter, Write};

use jiff::tz::TimeZone;

use crate::history::{History, Suspect};
use crate::report;

/// The standard output. When nobody reads it any more the rest is thrown away,
/// and the work and the exit code stay what they are.
pub(super) struct Output(pub(super) io::StdoutLock<'static>);

impl Write for Output {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        unless_closed(self.0.write(bytes), bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        unless_closed(self.0.flush(), ())
    }
}

fn unless_closed<T>(result: io::Result<T>, instead: T) -> io::Result<T> {
    match result {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(instead),
        result => result,
    }
}

/// The commands on the standard output, and below them where new secrets are
/// made.
pub(super) struct List<'a> {
    out: BufWriter<Output>,
    is_json: bool,
    action: Option<&'static str>,
    shown: Vec<&'a Suspect>,
    /// How many are certain, and how many are not.
    pub(super) counts: [usize; 2],
}

impl<'a> List<'a> {
    pub(super) fn new(is_json: bool, action: Option<&'static str>) -> Self {
        let out = BufWriter::new(Output(io::stdout().lock()));
        Self {
            out,
            is_json,
            action,
            shown: Vec::new(),
            counts: [0, 0],
        }
    }

    pub(super) fn add(
        &mut self,
        histories: &[History],
        suspects: &'a [Vec<Suspect>],
        mut heading: &str,
        of: impl Fn(&&'a Suspect) -> bool,
    ) -> io::Result<()> {
        for (history, suspects) in histories.iter().zip(suspects) {
            let part: Vec<&Suspect> = suspects.iter().filter(&of).collect();
            if part.is_empty() {
                continue;
            }
            if self.is_json {
                report::json(&mut self.out, history, &part, self.action)?;
            } else {
                let gap = if self.shown.is_empty() { "" } else { "\n" };
                write!(self.out, "{gap}{heading}")?;
                report::text(&mut self.out, history, &part, &TimeZone::system())?;
                heading = "";
            }
            for suspect in &part {
                self.counts[usize::from(!suspect.is_certain())] += 1;
            }
            self.shown.extend(part);
        }
        Ok(())
    }

    pub(super) fn finish(mut self) -> io::Result<()> {
        if !(self.is_json || self.shown.is_empty()) {
            writeln!(
                self.out,
                "\nReplace these, because removing one does not make it safe again:"
            )?;
            report::replacements(&mut self.out, &self.shown)?;
        }
        self.out.flush()
    }
}

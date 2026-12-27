//! Reads a history and finds the commands with a secret in it.

use std::collections::{BTreeSet, HashSet};
use std::fs::{File, OpenOptions};
use std::io::{self, Read};
use std::ops::Range;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

use aho_corasick::{AhoCorasick, MatchKind};

use crate::detect::{self, Found, Kind};
use crate::format::{self, Entry, Text};
use crate::problem::Problem;
use crate::program::Program;

/// The largest history that is read, in bytes.
pub const LARGEST: u64 = 256 << 20;

/// The content of a history and its entries.
#[derive(Debug)]
pub struct History {
    pub path: PathBuf,
    pub program: Program,
    pub content: Vec<u8>,
    pub entries: Vec<Entry>,
}

/// A command with at least one secret in it.
#[derive(Debug)]
pub struct Suspect {
    /// The number of the entry in the history.
    pub entry: usize,
    pub text: Text,
    pub secrets: Vec<Found>,
}

impl Suspect {
    pub fn is_certain(&self) -> bool {
        self.secrets.iter().any(|secret| secret.is_certain)
    }

    /// Where the secrets and their copies are in the command.
    pub fn places(&self) -> Vec<Range<usize>> {
        detect::with_copies(&self.text.bytes, &self.secrets)
    }

    pub fn values(&self) -> impl Iterator<Item = &[u8]> {
        self.secrets
            .iter()
            .map(|secret| &self.text.bytes[secret.place.clone()])
    }
}

impl History {
    pub fn new(path: PathBuf, program: Program, content: Vec<u8>) -> Self {
        let entries = format::entries(program, &content);
        Self {
            path,
            program,
            content,
            entries,
        }
    }

    pub fn suspects(&self) -> Vec<Suspect> {
        (0..self.entries.len())
            .filter_map(|entry| self.suspect(entry))
            .collect()
    }

    /// The entry with that number, when it has a secret.
    pub fn suspect(&self, entry: usize) -> Option<Suspect> {
        let place = self.entries.get(entry)?;
        let text = format::text(&self.content, place);
        let secrets = detect::secrets(&text.bytes, place.language);
        (!secrets.is_empty()).then_some(Suspect {
            entry,
            text,
            secrets,
        })
    }

    /// The number of the line in the file where a suspect has its first secret.
    pub fn line(&self, suspect: &Suspect) -> usize {
        let entry = &self.entries[suspect.entry];
        let place = suspect.text.in_file(&suspect.secrets[0].place).start;
        let before = &self.content[entry.body.start..place];
        entry.line + before.split(|byte| *byte == b'\n').count() - 1
    }
}

/// Finds the suspects of all histories. A secret that is known from one command
/// is also recognized where nothing else says that it is one.
pub fn suspects(histories: &[History]) -> Vec<Vec<Suspect>> {
    let mut all: Vec<Vec<Suspect>> = histories.iter().map(History::suspects).collect();
    let known = Known::new(all.iter().flatten());
    for (history, suspects) in histories.iter().zip(&mut all) {
        known.add_copies(history, suspects);
    }
    all
}

/// The suspects of `before` that are in the history now, which can have moved.
pub fn among(now: &History, before: &[Suspect], texts: &BTreeSet<&[u8]>) -> Vec<Suspect> {
    now.entries
        .iter()
        .enumerate()
        .filter_map(|(entry, place)| {
            let text = format::text(&now.content, place);
            if !texts.contains(text.bytes.as_slice()) {
                return None;
            }
            let same = before
                .iter()
                .find(|suspect| suspect.text.bytes == text.bytes)?;
            Some(Suspect {
                entry,
                secrets: same.secrets.clone(),
                text,
            })
        })
        .collect()
}

/// Secrets that are certain.
struct Known {
    /// Those that a place for a secret makes certain also elsewhere.
    all: HashSet<Vec<u8>>,
    /// Those that are unusual enough to be looked for in every place.
    kinds: Vec<Kind>,
    values: Option<AhoCorasick>,
}

impl Known {
    fn new<'a>(suspects: impl Iterator<Item = &'a Suspect>) -> Self {
        let mut known: Vec<(Vec<u8>, Kind)> = suspects
            .flat_map(|suspect| suspect.values().zip(&suspect.secrets))
            .filter(|(value, secret)| secret.is_certain && detect::is_covered_everywhere(value))
            .map(|(value, secret)| (value.to_vec(), secret.kind))
            .collect();
        let all = known.iter().map(|(value, _)| value.clone()).collect();
        known.retain(|(value, _)| detect::is_telling(value));
        known.sort_by(|one, other| one.0.cmp(&other.0));
        known.dedup_by(|one, other| one.0 == other.0);
        let values = AhoCorasick::builder()
            .match_kind(MatchKind::LeftmostLongest)
            .build(known.iter().map(|(value, _)| value))
            .ok()
            .filter(|_| !known.is_empty());
        Self {
            all,
            kinds: known.into_iter().map(|(_, kind)| kind).collect(),
            values,
        }
    }

    fn copies<'a>(
        &'a self,
        values: &'a AhoCorasick,
        text: &'a [u8],
    ) -> impl Iterator<Item = Found> + 'a {
        values
            .find_iter(text)
            .filter(|copy| detect::stands_alone(text, &copy.range()))
            .map(|copy| Found {
                place: copy.range(),
                kind: self.kinds[copy.pattern().as_usize()],
                is_certain: true,
            })
    }

    fn add_copies(&self, history: &History, suspects: &mut Vec<Suspect>) {
        if self.all.is_empty() {
            return;
        }
        let mut before = std::mem::take(suspects).into_iter().peekable();
        for (number, entry) in history.entries.iter().enumerate() {
            let mut suspect = before
                .next_if(|suspect| suspect.entry == number)
                .unwrap_or_else(|| Suspect {
                    entry: number,
                    text: format::text(&history.content, entry),
                    secrets: Vec::new(),
                });
            let text = &suspect.text.bytes;
            for secret in &mut suspect.secrets {
                secret.is_certain |= self.all.contains(&text[secret.place.clone()]);
            }
            if let Some(values) = &self.values {
                suspect.secrets.extend(self.copies(values, text));
                for word in detect::quoted_words(text, entry.language) {
                    let copies = self.copies(values, &word.bytes);
                    suspect.secrets.extend(copies.map(|copy| Found {
                        place: detect::with_quotes(text, word.typed(&copy.place)),
                        ..copy
                    }));
                }
            }
            suspect.secrets = detect::merge(suspect.secrets);
            if !suspect.secrets.is_empty() {
                suspects.push(suspect);
            }
        }
    }
}

/// Whether the permissions let other users read the file.
pub fn is_readable_by_others(path: &Path) -> bool {
    std::fs::metadata(path).is_ok_and(|details| details.mode() & 0o044 != 0)
}

/// The content of an ordinary file. A pipe is not waited for.
pub fn read(path: &Path) -> Result<Vec<u8>, Problem> {
    let problem = |source| Problem::Read {
        path: path.to_owned(),
        source,
    };
    let file = open(path).map_err(problem)?;
    let details = file.metadata().map_err(problem)?;
    if !details.is_file() {
        return Err(Problem::NotAFile(path.to_owned()));
    }
    read_all(&file, path)
}

/// What can be read, under the name that a problem gives it.
pub fn read_all(from: impl Read, path: &Path) -> Result<Vec<u8>, Problem> {
    let content = read_at_most(LARGEST, from).map_err(|source| Problem::Read {
        path: path.to_owned(),
        source,
    })?;
    content.ok_or_else(|| Problem::TooLarge(path.to_owned()))
}

/// Nothing when there is more, of which only one byte is read.
fn read_at_most(most: u64, from: impl Read) -> io::Result<Option<Vec<u8>>> {
    let mut content = Vec::new();
    from.take(most + 1).read_to_end(&mut content)?;
    Ok(Some(content).filter(|content| content.len() as u64 <= most))
}

fn open(path: &Path) -> io::Result<File> {
    let flags = rustix::fs::OFlags::NONBLOCK | rustix::fs::OFlags::NOCTTY;
    OpenOptions::new()
        .read(true)
        .custom_flags(flags.bits().cast_signed())
        .open(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Endless(u64);

    impl Read for Endless {
        fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
            self.0 += buffer.len() as u64;
            buffer.fill(b'a');
            Ok(buffer.len())
        }
    }

    #[test]
    fn stops_reading_what_is_too_large() {
        for (length, is_read) in [(0, true), (99, true), (100, true), (101, false)] {
            let content = vec![b'a'; length];
            let read = read_at_most(100, &content[..]).unwrap();
            assert_eq!(read, is_read.then_some(content));
        }
        let mut endless = Endless(0);
        assert_eq!(read_at_most(100, &mut endless).unwrap(), None);
        assert_eq!(endless.0, 101);
    }
}

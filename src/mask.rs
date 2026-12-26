//! Shows a command without its secrets.

use std::ops::Range;

use crate::detect::{self, Found};
use crate::problem::escape_bytes;

const MASK: &str = "********";
const WIDEST: usize = 110;
/// How much is shown before the first secret when the line is cut.
const BEFORE: usize = 50;

/// The line of the command with its first secret. Every secret is covered, every
/// other copy of it, and every word that looks like one that was not
/// recognized.
pub fn masked(text: &[u8], secrets: &[Found]) -> String {
    let covered = cover(text, secrets);
    let first = secrets.first().map_or(0, |secret| secret.place.start);
    let start = text[..first]
        .iter()
        .rposition(|byte| *byte == b'\n')
        .map_or(0, |at| at + 1);
    let end = text[first..]
        .iter()
        .position(|byte| *byte == b'\n')
        .map_or(text.len(), |length| first + length);
    let mut shown = String::new();
    let mut before = 0;
    let mut at = start;
    while at < end {
        let run = covered[at..end]
            .iter()
            .take_while(|is| **is == covered[at])
            .count();
        if covered[at] {
            if at <= first {
                before = shown.chars().count();
            }
            shown.push_str(MASK);
        } else {
            shown.push_str(&escape_bytes(&text[at..at + run]));
        }
        at += run;
    }
    let mut line = cut(&shown, before);
    if start > 0 {
        line.insert_str(0, "... ");
    }
    if text[end..].iter().any(|byte| !byte.is_ascii_whitespace()) {
        line.push_str(" ...");
    }
    line
}

fn cut(shown: &str, before: usize) -> String {
    let length = shown.chars().count();
    if length <= WIDEST {
        return shown.to_owned();
    }
    let start = if before + MASK.len() <= WIDEST {
        0
    } else {
        before - BEFORE
    };
    let mut line: String = shown.chars().skip(start).take(WIDEST).collect();
    if start > 0 {
        line.insert_str(0, "...");
    }
    if start + WIDEST < length {
        line.push_str("...");
    }
    line
}

fn cover(text: &[u8], secrets: &[Found]) -> Vec<bool> {
    let mut covered = vec![false; text.len()];
    let mut end = 0;
    for place in detect::with_copies(text, secrets) {
        hide_suspicious(text, end..place.start, &mut covered);
        covered[place.clone()].fill(true);
        end = place.end;
    }
    hide_suspicious(text, end..text.len(), &mut covered);
    covered
}

fn hide_suspicious(text: &[u8], part: Range<usize>, covered: &mut [bool]) {
    for word in detect::suspicious_words(&text[part.clone()]) {
        covered[part.start + word.start..part.start + word.end].fill(true);
    }
}

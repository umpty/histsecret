use proptest::prelude::*;

use super::*;
use crate::detect::{Found, Kind};

const PROGRAMS: [Program; 13] = [
    Program::Bash,
    Program::Zsh,
    Program::Fish,
    Program::PowerShell,
    Program::Ash,
    Program::Psql,
    Program::Mysql,
    Program::Mariadb,
    Program::Sqlite,
    Program::Redis,
    Program::Python,
    Program::Node,
    Program::Less,
];

/// Pieces that mean something to at least one format.
const PIECES: [&[u8]; 35] = [
    b"\n",
    b"\n",
    b"\n",
    b"\n",
    b"\\\n",
    b"`\n",
    b"\r\n",
    b"\r",
    b"\\",
    b"\\n",
    b"\\040",
    b"\x01",
    b"#1700000000\n",
    b"#12",
    b": 1700000000:0;",
    b"\\:",
    b": 1:",
    b"- cmd: ",
    b"  when: 1700000000\n",
    b"  paths:\n    - ",
    b"    - /x\n",
    b".less-history-file:\n",
    b".shell\n",
    b".search\n",
    b"\"",
    b"'",
    b"$(",
    b")",
    b"<<E\n",
    b"E\n",
    b" ",
    b"\x83",
    b"\xc3\xa9",
    b"\0",
    b"echo a",
];

const KIND: Kind = Kind {
    id: "test",
    title: "test",
    replace: "test",
};

fn suspect(history: &History, entry: usize) -> Suspect {
    let text = format::text(&history.content, &history.entries[entry]);
    let place = 0..text.bytes.len();
    let secrets = vec![Found {
        place,
        kind: KIND,
        is_certain: true,
    }];
    Suspect {
        entry,
        text,
        secrets,
    }
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 4000, ..ProptestConfig::default() })]

    /// The check in `without` compares with a second reading. It has to agree
    /// for everything that a program or a crash can leave in a file.
    #[test]
    fn any_commands_can_go_and_the_others_stay(
        pieces in prop::collection::vec(prop::sample::select(&PIECES[..]), 0..40),
        program in prop::sample::select(&PROGRAMS[..]),
        chosen in prop::collection::vec(any::<bool>(), 40),
        is_editline in any::<bool>(),
    ) {
        let start = if is_editline { &b"_HiStOrY_V2_\n"[..] } else { b"" };
        let history = History::new("x".into(), program, [start, &pieces.concat()].concat());
        // A line that fish did not write can keep a line below it from being taken
        // for a part of the command above, so taking it out is refused.
        let is_broken = |entry: &Entry| program == Program::Fish && entry.notation != Notation::Fish;
        prop_assume!(!history.entries.iter().any(is_broken));
        let suspects: Vec<Suspect> = (0..history.entries.len())
            .filter(|entry| chosen[*entry % chosen.len()])
            .map(|entry| suspect(&history, entry))
            .collect();
        let suspects: Vec<&Suspect> = suspects.iter().collect();
        let left = without(&history, &suspects, Way::Remove);
        prop_assert!(left.is_ok(), "{program}: {}", history.content.escape_ascii());
        let left = History::new("x".into(), program, left.unwrap_or_default());
        let is_by_line = matches!(program, Program::Bash | Program::Ash);
        prop_assert!(is_by_line || left.entries.len() == history.entries.len() - suspects.len());
    }

    /// Every byte of a file is in a command or in a line of the layout.
    #[test]
    fn nothing_in_a_file_goes_unseen(
        pieces in prop::collection::vec(prop::sample::select(&PIECES[..]), 0..40),
        program in prop::sample::select(&PROGRAMS[..]),
    ) {
        let history = History::new("x".into(), program, pieces.concat());
        let mut end = 0;
        for entry in &history.entries {
            prop_assert!(entry.lines.start >= end && entry.lines.end > entry.lines.start);
            prop_assert!(entry.lines.start <= entry.body.start && entry.body.end <= entry.lines.end);
            for line in history.content[end..entry.lines.start].split(|byte| *byte == b'\n') {
                let is_layout = line.is_empty() || line.starts_with(b"#") || line.starts_with(b".") || line == b"_HiStOrY_V2_";
                prop_assert!(is_layout, "{}: {}", program, line.escape_ascii());
            }
            end = entry.lines.end;
        }
    }
}

/// The check has to notice each way in which a change can go wrong.
#[test]
fn a_wrong_result_is_not_used() {
    let old = History::new(
        "x".into(),
        Program::Zsh,
        b": 1:0;a\n: 2:0;b secret\n: 3:0;c\n".to_vec(),
    );
    let suspect = suspect(&old, 1);
    let judge = |content: &str, way| {
        let new = History::new("x".into(), Program::Zsh, content.into());
        is_right(&old, &new, &[&suspect], way)
    };
    assert!(judge(": 1:0;a\n: 3:0;c\n", Way::Remove));
    for wrong in [
        ": 1:0;a\n",
        ": 1:0;a\n: 3:0;d\n",
        ": 1:0;a\n: 4:0;c\n",
        ": 3:0;c\n: 1:0;a\n",
        ": 1:0;a\n: 2:0;b secret\n: 3:0;c\n",
        ": 1:0;a\n: 3:0;c\n: 5:0;e\n",
        "",
    ] {
        assert!(!judge(wrong, Way::Remove), "{wrong}");
    }
    assert!(judge(": 1:0;a\n: 2:0;REDACTED\n: 3:0;c\n", Way::Mask));
    for wrong in [
        ": 1:0;a\n: 3:0;c\n",
        ": 1:0;a\n: 2:0;b secret REDACTED\n: 3:0;c\n",
        ": 1:0;z\n: 2:0;REDACTED\n: 3:0;c\n",
    ] {
        assert!(!judge(wrong, Way::Mask), "{wrong}");
    }
}

/// Without its first line, this file would be read in another notation.
#[test]
fn refuses_when_the_rest_would_be_read_in_another_way() {
    let history = History::new(
        "x".into(),
        Program::Psql,
        b"a\n_HiStOrY_V2_\nb\\040c\n".to_vec(),
    );
    let suspect = suspect(&history, 0);
    assert_eq!(without(&history, &[&suspect], Way::Remove), Err(Unsafe));
}

use super::Text;

/// Undoes `strvis`, in each of the notations that `strunvis` reads.
pub(super) fn decode(raw: &[u8], base: usize) -> Text {
    let mut text = Text::with_capacity(raw.len());
    let mut at = 0;
    while at < raw.len() {
        let (byte, length) = match raw[at] {
            b'\\' => {
                escape(&raw[at + 1..]).map_or((Some(b'\\'), 1), |(byte, more)| (byte, more + 1))
            }
            1 => (Some(b'\n'), 1),
            byte => (Some(byte), 1),
        };
        if let Some(byte) = byte {
            let byte = if byte == 1 { b'\n' } else { byte };
            text.push(byte, base + at);
        }
        at += length;
    }
    text.end(base + raw.len())
}

/// The byte that an escape stands for, if any, and the length without the
/// backslash.
fn escape(rest: &[u8]) -> Option<(Option<u8>, usize)> {
    let simple = |byte| Some((Some(byte), 1));
    match rest {
        [a @ b'0'..=b'7', b @ b'0'..=b'7', c @ b'0'..=b'7', ..] => {
            let value =
                (u32::from(a - b'0') << 6) | (u32::from(b - b'0') << 3) | u32::from(c - b'0');
            Some((u8::try_from(value).ok(), 3))
        }
        [b'0', ..] => simple(0),
        [b'\\', ..] => simple(b'\\'),
        [b'M', b'-', byte, ..] => Some((Some(byte | 0x80), 3)),
        [b'M', b'^', byte, ..] => Some((Some(control(*byte) | 0x80), 3)),
        [b'^', byte, ..] => Some((Some(control(*byte)), 2)),
        [b'n', ..] => simple(b'\n'),
        [b'r', ..] => simple(b'\r'),
        [b't', ..] => simple(b'\t'),
        [b's', ..] => simple(b' '),
        [b'b', ..] => simple(8),
        [b'a', ..] => simple(7),
        [b'v', ..] => simple(11),
        [b'f', ..] => simple(12),
        [b'E', ..] => simple(27),
        [b'$', ..] => Some((None, 1)),
        _ => None,
    }
}

fn control(byte: u8) -> u8 {
    if byte == b'?' { 0x7f } else { byte & 0x1f }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undoes_every_escape_and_knows_where_it_was() {
        for (raw, expected) in [
            (&br"a\040b"[..], &b"a b"[..]),
            (br"\\", br"\"),
            (br"\^A\^?", b"\x01\x7f"),
            (br"\M-C\M-)", b"\xc3\xa9"),
            (br"\M^C", b"\x83"),
            (br"\n\r\t\s\b\a\v\f\E\0", b"\n\r\t \x08\x07\x0b\x0c\x1b\0"),
            (br"a\$b", b"ab"),
            (br"\q\", br"\q\"),
            (b"a\x01b\\001c", b"a\nb\nc"),
        ] {
            // The mark that psql uses for a line break is one here as well.
            let expected: Vec<u8> = expected
                .iter()
                .map(|byte| if *byte == 1 { b'\n' } else { *byte })
                .collect();
            assert_eq!(decode(raw, 0).bytes, expected, "{}", raw.escape_ascii());
        }
        let text = decode(br"x\040yz", 100);
        assert_eq!(text.in_file(&(1..3)), 101..106);
    }
}

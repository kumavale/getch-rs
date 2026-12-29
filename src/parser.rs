use crate::Key;
use std::io;

const ESC: u8 = 0x1b;

/// Decodes a key from the first byte and reads any additional bytes it needs from the iterator.
pub(super) fn parse_key(
    first: u8,
    bytes: &mut impl Iterator<Item = io::Result<u8>>,
) -> io::Result<Key> {
    Ok(match first {
        ESC => parse_escape(bytes)?,
        b'\0' => Key::EOF,
        b'\n' | b'\r' => Key::Char('\r'),
        b'\t' => Key::Char('\t'),
        0x08 => Key::Backspace,
        0x7f => Key::Delete,
        0x01..=0x1a => Key::Ctrl(char::from(first - 1 + b'a')),
        0x1c..=0x1f => Key::Ctrl(char::from(first - 0x1c + b'4')),
        _ => parse_utf8_char(first, bytes).map_or_else(Key::Other, Key::Char),
    })
}

fn parse_escape(bytes: &mut impl Iterator<Item = io::Result<u8>>) -> io::Result<Key> {
    Ok(match bytes.next().transpose()? {
        None => Key::Esc,
        Some(b'[') => parse_csi(bytes)?,
        Some(b'O') => match bytes.next() {
            Some(Ok(c @ b'P'..=b'S')) => Key::F(c - b'P' + 1),
            Some(Ok(c)) => Key::Other(vec![ESC, b'O', c]),
            _ => Key::Other(vec![ESC, b'O']),
        },
        Some(c) => parse_utf8_char(c, bytes).map_or_else(Key::Other, Key::Alt),
    })
}

/// Decodes the rest of a control sequence after the caller has read the CSI prefix (`ESC [`).
fn parse_csi(bytes: &mut impl Iterator<Item = io::Result<u8>>) -> io::Result<Key> {
    Ok(match bytes.next() {
        Some(Ok(b'[')) => match bytes.next() {
            Some(Ok(c @ b'A'..=b'E')) => Key::F(c - b'A' + 1),
            Some(Ok(c)) => Key::Other(vec![ESC, b'[', b'[', c]),
            _ => Key::Other(vec![ESC, b'[', b'[']),
        },
        Some(Ok(b'A')) => Key::Up,
        Some(Ok(b'B')) => Key::Down,
        Some(Ok(b'C')) => Key::Right,
        Some(Ok(b'D')) => Key::Left,
        Some(Ok(b'F')) => Key::End,
        Some(Ok(b'H')) => Key::Home,
        Some(Ok(b'Z')) => Key::BackTab,
        Some(Ok(c @ b'0'..=b'9')) => parse_numbered_csi(c, bytes)?,
        Some(Ok(c)) => Key::Other(vec![ESC, b'[', c]),
        _ => Key::Other(vec![ESC, b'[']),
    })
}

fn parse_numbered_csi(
    first: u8,
    bytes: &mut impl Iterator<Item = io::Result<u8>>,
) -> io::Result<Key> {
    let mut sequence = vec![ESC, b'[', first];
    for byte in bytes {
        let byte = byte?;
        if byte == b'~' {
            return Ok(decode_tilde_key(sequence));
        }
        sequence.push(byte);
        if (b'@'..=b'~').contains(&byte) {
            break;
        }
    }
    Ok(Key::Other(sequence))
}

fn decode_tilde_key(mut sequence: Vec<u8>) -> Key {
    let numbers: Option<Vec<u8>> = std::str::from_utf8(&sequence[2..])
        .ok()
        .and_then(|s| s.split(';').map(|n| n.parse().ok()).collect());
    let Some(numbers) = numbers else {
        // Preserve the complete input when a parameter is malformed.
        sequence.push(b'~');
        return Key::Other(sequence);
    };

    // Preserve the existing Other payload for unsupported '~' sequences.
    let &[code] = numbers.as_slice() else {
        return Key::Other(sequence);
    };
    match code {
        1 | 7 => Key::Home,
        2 => Key::Insert,
        3 => Key::Delete,
        4 | 8 => Key::End,
        5 => Key::PageUp,
        6 => Key::PageDown,
        11..=15 => Key::F(code - 10),
        17..=21 => Key::F(code - 11),
        23..=24 => Key::F(code - 12),
        _ => {
            sequence.push(code);
            Key::Other(sequence)
        }
    }
}

fn parse_utf8_char(
    first: u8,
    bytes: &mut impl Iterator<Item = io::Result<u8>>,
) -> Result<char, Vec<u8>> {
    if first.is_ascii() {
        return Ok(char::from(first));
    }

    // Keep up to four bytes so incomplete or invalid input can be returned as Other.
    let mut buf = [first, 0, 0, 0];
    for i in 1..buf.len() {
        let Some(Ok(next)) = bytes.next() else {
            return Err(buf[..i].to_vec());
        };
        buf[i] = next;
        if let Ok(text) = std::str::from_utf8(&buf[..=i]) {
            return Ok(text.chars().next().unwrap());
        }
    }
    Err(buf.to_vec())
}

#[cfg(test)]
mod tests {
    use super::{Key, parse_key};
    use std::io;

    fn assert_key(input: &[u8], expected: Key) {
        let (&first, rest) = input.split_first().unwrap();
        let mut bytes = rest.iter().copied().map(Ok);
        assert_eq!(parse_key(first, &mut bytes).unwrap(), expected, "{input:?}");
        assert!(bytes.next().is_none(), "unconsumed bytes in {input:?}");
    }

    #[test]
    fn printable_ascii() {
        for byte in b' '..=b'~' {
            assert_key(&[byte], Key::Char(char::from(byte)));
        }
    }

    #[test]
    fn special_bytes_take_precedence_over_ctrl_letters() {
        for (byte, key) in [
            (0, Key::EOF),
            (8, Key::Backspace),
            (b'\t', Key::Char('\t')),
            (b'\n', Key::Char('\r')),
            (b'\r', Key::Char('\r')),
            (0x1b, Key::Esc),
            (0x7f, Key::Delete),
        ] {
            assert_key(&[byte], key);
        }
    }

    #[test]
    fn ctrl_letters_and_digits() {
        for (byte, letter) in (1..=26).zip('a'..='z') {
            if !matches!(byte, 8 | 9 | 10 | 13) {
                assert_key(&[byte], Key::Ctrl(letter));
            }
        }
        for (byte, digit) in (0x1c..=0x1f).zip('4'..='7') {
            assert_key(&[byte], Key::Ctrl(digit));
        }
    }

    #[test]
    fn utf8_characters_with_and_without_alt() {
        for ch in ['x', 'é', 'あ', '🦀'] {
            assert_key(ch.to_string().as_bytes(), Key::Char(ch));
            assert_key(format!("\x1b{ch}").as_bytes(), Key::Alt(ch));
        }
    }

    #[test]
    fn invalid_or_incomplete_utf8_returns_other() {
        assert_key(b"\xe3\x81", Key::Other(vec![0xe3, 0x81]));
        assert_key(b"\xff\xff\xff\xff", Key::Other(vec![0xff; 4]));
        assert_key(b"\x1b\xc3", Key::Other(vec![0xc3]));
    }

    #[test]
    fn csi_navigation_and_backtab() {
        for (suffix, key) in [
            (b'A', Key::Up),
            (b'B', Key::Down),
            (b'C', Key::Right),
            (b'D', Key::Left),
            (b'F', Key::End),
            (b'H', Key::Home),
            (b'Z', Key::BackTab),
        ] {
            assert_key(&[0x1b, b'[', suffix], key);
        }
    }

    #[test]
    fn numbered_csi_navigation_and_editing_keys() {
        for (code, key) in [
            (1, Key::Home),
            (2, Key::Insert),
            (3, Key::Delete),
            (4, Key::End),
            (5, Key::PageUp),
            (6, Key::PageDown),
            (7, Key::Home),
            (8, Key::End),
        ] {
            assert_key(format!("\x1b[{code}~").as_bytes(), key);
        }
    }

    #[test]
    fn function_keys_in_all_supported_encodings() {
        for (number, suffix) in (1..=4).zip(b'P'..=b'S') {
            assert_key(&[0x1b, b'O', suffix], Key::F(number));
        }
        for (number, suffix) in (1..=5).zip(b'A'..=b'E') {
            assert_key(&[0x1b, b'[', b'[', suffix], Key::F(number));
        }
        let codes = [11, 12, 13, 14, 15, 17, 18, 19, 20, 21, 23, 24];
        for (number, code) in (1..=12).zip(codes) {
            assert_key(format!("\x1b[{code}~").as_bytes(), Key::F(number));
        }
    }

    #[test]
    fn unknown_escape_sequences_preserve_their_bytes() {
        for input in [
            &b"\x1bO"[..],
            b"\x1bOT",
            b"\x1b[",
            b"\x1b[X",
            b"\x1b[[",
            b"\x1b[[F",
            b"\x1b[1;5A",
        ] {
            assert_key(input, Key::Other(input.to_vec()));
        }
    }

    #[test]
    fn unsupported_numbered_keys_use_the_current_other_payload() {
        // The parser omits '~' and appends the numeric value only for a single parameter.
        assert_key(b"\x1b[16~", Key::Other(b"\x1b[16\x10".to_vec()));
        assert_key(b"\x1b[3;2~", Key::Other(b"\x1b[3;2".to_vec()));
    }

    #[test]
    fn truncated_numbered_csi_returns_the_bytes_read() {
        for input in [&b"\x1b[1"[..], b"\x1b[12;", b"\x1b[1;5"] {
            assert_key(input, Key::Other(input.to_vec()));
        }
    }

    #[test]
    fn malformed_csi_parameters_preserve_the_entire_sequence() {
        for input in [&b"\x1b[1;~"[..], b"\x1b[1;;2~", b"\x1b[1:2~", b"\x1b[1;?~"] {
            assert_key(input, Key::Other(input.to_vec()));
        }
    }

    #[test]
    fn out_of_range_csi_parameters_return_other() {
        for input in [
            &b"\x1b[256~"[..],
            b"\x1b[1;999~",
            b"\x1b[99999999999999999999~",
        ] {
            assert_key(input, Key::Other(input.to_vec()));
        }
    }

    #[test]
    fn invalid_utf8_in_csi_parameters_preserves_raw_bytes() {
        let input = b"\x1b[1\xff~";
        assert_key(input, Key::Other(input.to_vec()));
    }

    #[test]
    fn read_error_immediately_after_escape_is_propagated() {
        let mut bytes = std::iter::once(Err(io::Error::from(io::ErrorKind::BrokenPipe)));
        let error = parse_key(0x1b, &mut bytes).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
    }
}

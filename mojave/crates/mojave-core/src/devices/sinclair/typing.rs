//! Host-layout typing. A character becomes a Sinclair legend chord.

/// Row bits for `ch`. SHIFT is A8 bit 0. A character with no legend is `None`.
pub fn rows_for(ch: char) -> Option<[u8; 8]> {
    let (row, bit, shift) = legend(ch)?;
    let mut rows = [0u8; 8];
    rows[usize::from(row)] |= 1 << bit;
    if shift {
        rows[0] |= 1 << 0;
    }
    Some(rows)
}

/// Shared letter and digit chords. `"` is SHIFT and Y. `\n` is NEWLINE (A14 bit 0).
/// A lowercase letter leaves SHIFT up.
fn legend(ch: char) -> Option<(u8, u8, bool)> {
    if ch.is_ascii_alphabetic() {
        let (row, bit) = letter(ch.to_ascii_uppercase());
        return Some((row, bit, false));
    }
    if ch.is_ascii_digit() {
        let (row, bit) = digit(ch);
        return Some((row, bit, false));
    }
    Some(match ch {
        '.' => (7, 1, false),
        ' ' => (7, 0, false),
        '\r' | '\n' => (6, 0, false),
        ':' => (0, 1, true),
        ';' => (0, 2, true),
        '?' => (0, 3, true),
        '/' => (0, 4, true),
        '"' => (5, 4, true),
        '$' => (5, 3, true),
        '(' => (5, 2, true),
        ')' => (5, 1, true),
        '*' => (5, 0, true),
        '=' => (6, 1, true),
        '+' => (6, 2, true),
        '-' => (6, 3, true),
        ',' => (7, 1, true),
        '>' => (7, 2, true),
        '<' => (7, 3, true),
        '£' => (7, 0, true),
        _ => return None,
    })
}

fn letter(ch: char) -> (u8, u8) {
    match ch {
        'A' => (1, 0),
        'S' => (1, 1),
        'D' => (1, 2),
        'F' => (1, 3),
        'G' => (1, 4),
        'Q' => (2, 0),
        'W' => (2, 1),
        'E' => (2, 2),
        'R' => (2, 3),
        'T' => (2, 4),
        'P' => (5, 0),
        'O' => (5, 1),
        'I' => (5, 2),
        'U' => (5, 3),
        'Y' => (5, 4),
        'L' => (6, 1),
        'K' => (6, 2),
        'J' => (6, 3),
        'H' => (6, 4),
        'Z' => (0, 1),
        'X' => (0, 2),
        'C' => (0, 3),
        'V' => (0, 4),
        'M' => (7, 2),
        'N' => (7, 3),
        _ => (7, 4),
    }
}

fn digit(ch: char) -> (u8, u8) {
    match ch {
        '1' => (3, 0),
        '2' => (3, 1),
        '3' => (3, 2),
        '4' => (3, 3),
        '5' => (3, 4),
        '0' => (4, 0),
        '9' => (4, 1),
        '8' => (4, 2),
        '7' => (4, 3),
        _ => (4, 4),
    }
}

#[cfg(test)]
mod tests {
    use super::rows_for;

    #[test]
    fn a_letter_is_unshifted_and_a_quote_is_shift_and_y() {
        let z = rows_for('z').expect("z");
        assert_eq!(z[0], 0x02);
        assert_eq!(rows_for('Z').expect("Z")[0], 0x02);
        assert_eq!(z[1], 0);
        let quote = rows_for('"').expect("quote");
        assert_eq!(quote[0], 0x01);
        assert_eq!(quote[5], 0x10);
        assert!(rows_for('\u{01}').is_none());
    }
}

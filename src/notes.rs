//! Note names.

const NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// The note's letter without the octave, such as `"F#"`.
pub fn note_letter(midi: i32) -> &'static str {
    NAMES[midi.rem_euclid(12) as usize]
}

/// The note's octave in scientific pitch notation, where middle C (MIDI 60) is C4.
pub fn note_octave(midi: i32) -> i32 {
    midi.div_euclid(12) - 1
}

pub fn note_name(midi: i32) -> String {
    format!("{}{}", note_letter(midi), note_octave(midi))
}

/// Reads a note name such as `"C4"`, `"F#3"` or `"Bb2"`, or a MIDI note number.
pub fn parse_note(text: &str) -> Option<i32> {
    let text = text.trim();
    if let Ok(number) = text.parse::<i32>() {
        return (0..=127).contains(&number).then_some(number);
    }
    let mut chars = text.chars();
    let letter = chars.next()?.to_ascii_uppercase();
    let base = match letter {
        'C' => 0,
        'D' => 2,
        'E' => 4,
        'F' => 5,
        'G' => 7,
        'A' => 9,
        'B' => 11,
        _ => return None,
    };
    let rest = chars.as_str();
    let (accidental, octave) = match rest.chars().next() {
        Some('#') => (1, &rest[1..]),
        Some('b') => (-1, &rest[1..]),
        _ => (0, rest),
    };
    let octave: i32 = octave.trim().parse().ok()?;
    let midi = (octave + 1) * 12 + base + accidental;
    (0..=127).contains(&midi).then_some(midi)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_notes_in_scientific_pitch() {
        assert_eq!(note_name(69), "A4");
        assert_eq!(note_name(60), "C4");
        assert_eq!(note_name(40), "E2");
        assert_eq!(note_name(23), "B0");
        assert_eq!(note_name(66), "F#4");
    }

    #[test]
    fn reads_note_names_and_numbers() {
        assert_eq!(parse_note("C4"), Some(60));
        assert_eq!(parse_note("f#3"), Some(54));
        assert_eq!(parse_note("Bb2"), Some(46));
        assert_eq!(parse_note("C-1"), Some(0));
        assert_eq!(parse_note("64"), Some(64));
        assert_eq!(parse_note("H2"), None);
        assert_eq!(parse_note("200"), None);
    }
}

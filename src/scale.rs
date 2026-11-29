//! Scales, and snapping a note to the nearest note of one.

use nice_plug::prelude::Enum;

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scale {
    #[id = "chromatic"]
    Chromatic,
    #[id = "major"]
    Major,
    #[id = "minor"]
    #[name = "Natural minor"]
    Minor,
    #[id = "harmonic-minor"]
    #[name = "Harmonic minor"]
    HarmonicMinor,
    #[id = "melodic-minor"]
    #[name = "Melodic minor"]
    MelodicMinor,
    #[id = "dorian"]
    Dorian,
    #[id = "phrygian"]
    Phrygian,
    #[id = "lydian"]
    Lydian,
    #[id = "mixolydian"]
    Mixolydian,
    #[id = "locrian"]
    Locrian,
    #[id = "major-pentatonic"]
    #[name = "Major pentatonic"]
    MajorPentatonic,
    #[id = "minor-pentatonic"]
    #[name = "Minor pentatonic"]
    MinorPentatonic,
    #[id = "blues"]
    Blues,
}

impl Scale {
    /// The pitch classes in the scale, as a bit per semitone above the root.
    pub fn mask(self) -> u16 {
        let degrees: &[u8] = match self {
            Scale::Chromatic => &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11],
            Scale::Major => &[0, 2, 4, 5, 7, 9, 11],
            Scale::Minor => &[0, 2, 3, 5, 7, 8, 10],
            Scale::HarmonicMinor => &[0, 2, 3, 5, 7, 8, 11],
            Scale::MelodicMinor => &[0, 2, 3, 5, 7, 9, 11],
            Scale::Dorian => &[0, 2, 3, 5, 7, 9, 10],
            Scale::Phrygian => &[0, 1, 3, 5, 7, 8, 10],
            Scale::Lydian => &[0, 2, 4, 6, 7, 9, 11],
            Scale::Mixolydian => &[0, 2, 4, 5, 7, 9, 10],
            Scale::Locrian => &[0, 1, 3, 5, 6, 8, 10],
            Scale::MajorPentatonic => &[0, 2, 4, 7, 9],
            Scale::MinorPentatonic => &[0, 3, 5, 7, 10],
            Scale::Blues => &[0, 3, 5, 6, 7, 10],
        };
        degrees.iter().fold(0, |mask, d| mask | 1 << d)
    }

    /// Whether `note` is in the scale built on `root`.
    pub fn contains(self, root: i32, note: i32) -> bool {
        self.mask() & 1 << (note - root).rem_euclid(12) != 0
    }

    /// Moves `note` to the nearest note in the scale built on `root`. A note halfway between
    /// two goes down, so quantizing never raises a note further than it lowers one.
    pub fn quantize(self, root: i32, note: i32) -> i32 {
        for distance in 0..12 {
            if self.contains(root, note - distance) {
                return note - distance;
            }
            if self.contains(root, note + distance) {
                return note + distance;
            }
        }
        note
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chromatic_leaves_every_note() {
        for note in 0..128 {
            assert_eq!(Scale::Chromatic.quantize(60, note), note);
        }
    }

    #[test]
    fn snaps_to_the_nearest_note_and_rounds_ties_down() {
        // C major: C# is halfway between C and D, so it goes down to C.
        assert_eq!(Scale::Major.quantize(60, 61), 60);
        assert_eq!(Scale::Major.quantize(60, 66), 65); // F# -> F
        assert_eq!(Scale::Major.quantize(60, 64), 64); // E stays

        // A minor pentatonic: A C D E G. B is closer to C than to A.
        assert_eq!(Scale::MinorPentatonic.quantize(57, 59), 60);
        // The scale repeats in every octave, below the root too.
        assert_eq!(Scale::Major.quantize(60, 49), 48);
    }

    #[test]
    fn quantized_notes_are_in_the_scale() {
        for scale in [
            Scale::Major,
            Scale::Blues,
            Scale::Locrian,
            Scale::HarmonicMinor,
        ] {
            for root in 0..12 {
                for note in 0..128 {
                    assert!(scale.contains(root, scale.quantize(root, note)));
                }
            }
        }
    }
}

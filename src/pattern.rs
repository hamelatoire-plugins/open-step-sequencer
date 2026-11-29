//! The patterns: what each step of each lane holds, stored so the editor can change it while
//! the audio thread reads it, and saved with the host's session (ADR 0004).

use nice_plug::params::persist::PersistentField;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicU8, Ordering};

/// How many pattern slots there are.
pub const PATTERNS: usize = 8;
/// The most steps a lane can have.
pub const MAX_STEPS: usize = 64;
/// How far the pitch lane reaches either way, in semitones.
pub const PITCH_RANGE: i32 = 24;
/// The most notes a step can repeat.
pub const MAX_RATCHET: u8 = 8;

/// The lanes of a pattern. Each has its own length, so lanes of different lengths drift
/// against each other into longer, polymetric patterns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lane {
    On,
    Pitch,
    Velocity,
    Gate,
    Probability,
    Ratchet,
    Tie,
}

pub const LANES: usize = 7;

impl Lane {
    pub const ALL: [Lane; LANES] = [
        Lane::On,
        Lane::Pitch,
        Lane::Velocity,
        Lane::Gate,
        Lane::Probability,
        Lane::Ratchet,
        Lane::Tie,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn name(self) -> &'static str {
        match self {
            Lane::On => "Steps",
            Lane::Pitch => "Pitch",
            Lane::Velocity => "Velocity",
            Lane::Gate => "Gate",
            Lane::Probability => "Chance",
            Lane::Ratchet => "Ratchet",
            Lane::Tie => "Tie",
        }
    }

    /// The smallest and largest value a step holds, as stored.
    pub fn range(self) -> (u8, u8) {
        match self {
            Lane::On | Lane::Tie => (0, 1),
            Lane::Pitch => (pitch_to_raw(-PITCH_RANGE), pitch_to_raw(PITCH_RANGE)),
            Lane::Velocity => (1, 127),
            Lane::Gate => (1, 100),
            Lane::Probability => (0, 100),
            Lane::Ratchet => (1, MAX_RATCHET),
        }
    }

    /// What a new or cleared step holds.
    pub fn default_value(self) -> u8 {
        match self {
            Lane::On | Lane::Tie => 0,
            Lane::Pitch => pitch_to_raw(0),
            Lane::Velocity => 100,
            Lane::Gate => 50,
            Lane::Probability => 100,
            Lane::Ratchet => 1,
        }
    }

    /// Whether the lane is a row of switches rather than a row of values.
    pub fn is_switch(self) -> bool {
        matches!(self, Lane::On | Lane::Tie)
    }

    /// A step's value as the editor shows it.
    pub fn format(self, raw: u8) -> String {
        match self {
            Lane::On | Lane::Tie => if raw != 0 { "on" } else { "off" }.to_owned(),
            Lane::Pitch => format!("{:+}", raw_to_pitch(raw)),
            Lane::Velocity => raw.to_string(),
            Lane::Gate | Lane::Probability => format!("{raw}%"),
            Lane::Ratchet => format!("×{raw}"),
        }
    }
}

/// The pitch lane stores semitones above the root with this offset, so it fits in a `u8`.
const PITCH_OFFSET: i32 = 64;

pub fn pitch_to_raw(semitones: i32) -> u8 {
    (semitones.clamp(-PITCH_RANGE, PITCH_RANGE) + PITCH_OFFSET) as u8
}

pub fn raw_to_pitch(raw: u8) -> i32 {
    raw as i32 - PITCH_OFFSET
}

/// One pattern as plain values: what the sequencer reads. The plugin copies the current
/// pattern out of the [`PatternBank`] at the start of every block.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PatternData {
    pub steps: [[u8; MAX_STEPS]; LANES],
    /// How many steps each lane plays, from 1 to [`MAX_STEPS`].
    pub lengths: [u8; LANES],
}

impl Default for PatternData {
    /// Sixteen empty steps at the root note.
    fn default() -> Self {
        let mut steps = [[0; MAX_STEPS]; LANES];
        for lane in Lane::ALL {
            steps[lane.index()] = [lane.default_value(); MAX_STEPS];
        }
        Self {
            steps,
            lengths: [16; LANES],
        }
    }
}

impl PatternData {
    pub fn get(&self, lane: Lane, step: usize) -> u8 {
        self.steps[lane.index()][step]
    }

    pub fn set(&mut self, lane: Lane, step: usize, value: u8) {
        let (min, max) = lane.range();
        self.steps[lane.index()][step] = value.clamp(min, max);
    }

    pub fn length(&self, lane: Lane) -> usize {
        (self.lengths[lane.index()] as usize).clamp(1, MAX_STEPS)
    }

    pub fn set_length(&mut self, lane: Lane, length: usize) {
        self.lengths[lane.index()] = length.clamp(1, MAX_STEPS) as u8;
    }
}

/// The patterns as atomics, so the editor writes steps and the audio thread reads them
/// without a lock.
pub struct PatternBank {
    steps: Box<[AtomicU8]>,
    lengths: Box<[AtomicU8]>,
}

impl Default for PatternBank {
    fn default() -> Self {
        let bank = Self {
            steps: (0..PATTERNS * LANES * MAX_STEPS)
                .map(|_| AtomicU8::new(0))
                .collect(),
            lengths: (0..PATTERNS * LANES).map(|_| AtomicU8::new(16)).collect(),
        };
        for pattern in 0..PATTERNS {
            bank.store(pattern, &demo_pattern(pattern));
        }
        bank
    }
}

impl PatternBank {
    fn cell(pattern: usize, lane: Lane, step: usize) -> usize {
        (pattern * LANES + lane.index()) * MAX_STEPS + step
    }

    pub fn get(&self, pattern: usize, lane: Lane, step: usize) -> u8 {
        self.steps[Self::cell(pattern, lane, step)].load(Ordering::Relaxed)
    }

    pub fn set(&self, pattern: usize, lane: Lane, step: usize, value: u8) {
        let (min, max) = lane.range();
        self.steps[Self::cell(pattern, lane, step)].store(value.clamp(min, max), Ordering::Relaxed);
    }

    pub fn length(&self, pattern: usize, lane: Lane) -> usize {
        (self.lengths[pattern * LANES + lane.index()].load(Ordering::Relaxed) as usize)
            .clamp(1, MAX_STEPS)
    }

    pub fn set_length(&self, pattern: usize, lane: Lane, length: usize) {
        self.lengths[pattern * LANES + lane.index()]
            .store(length.clamp(1, MAX_STEPS) as u8, Ordering::Relaxed);
    }

    /// Copies a pattern out, without allocating, for the audio thread.
    pub fn load_into(&self, pattern: usize, data: &mut PatternData) {
        for lane in Lane::ALL {
            for step in 0..MAX_STEPS {
                data.steps[lane.index()][step] = self.get(pattern, lane, step);
            }
            data.lengths[lane.index()] = self.length(pattern, lane) as u8;
        }
    }

    pub fn load(&self, pattern: usize) -> PatternData {
        let mut data = PatternData::default();
        self.load_into(pattern, &mut data);
        data
    }

    pub fn store(&self, pattern: usize, data: &PatternData) {
        for lane in Lane::ALL {
            for step in 0..MAX_STEPS {
                self.set(pattern, lane, step, data.get(lane, step));
            }
            self.set_length(pattern, lane, data.length(lane));
        }
    }
}

/// The first pattern is a short phrase so the plugin makes sound as soon as it's loaded. The
/// others start empty.
fn demo_pattern(pattern: usize) -> PatternData {
    let mut data = PatternData::default();
    if pattern == 0 {
        let pitches = [0, 0, 7, 0, 3, 0, 10, 12, 0, 0, 7, 0, 5, 3, 0, -2];
        for (step, &pitch) in pitches.iter().enumerate() {
            data.set(Lane::On, step, u8::from(step % 4 != 1 && step != 9));
            data.set(Lane::Pitch, step, pitch_to_raw(pitch));
            data.set(Lane::Velocity, step, if step % 4 == 0 { 120 } else { 90 });
        }
        data.set(Lane::Tie, 6, 1);
    }
    data
}

/// The tools the editor offers, which rewrite one lane of a pattern.
pub mod tools {
    use super::*;

    /// A small, fast random number generator (SplitMix64). The same seed gives the same
    /// numbers, which the tests and the sequencer's chance rely on.
    #[derive(Debug, Clone)]
    pub struct Rng(u64);

    impl Rng {
        pub fn new(seed: u64) -> Self {
            Self(seed)
        }

        pub fn next_u64(&mut self) -> u64 {
            self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
            mix(self.0)
        }

        /// A number from `0` to `n - 1`.
        pub fn below(&mut self, n: u64) -> u64 {
            self.next_u64() % n.max(1)
        }
    }

    /// SplitMix64's output function: spreads the bits of `x` so close inputs give unrelated
    /// outputs.
    pub fn mix(mut x: u64) -> u64 {
        x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        x ^ (x >> 31)
    }

    /// Puts every step of the lane back to its default.
    pub fn clear(data: &mut PatternData, lane: Lane) {
        for step in 0..MAX_STEPS {
            data.set(lane, step, lane.default_value());
        }
    }

    /// Rotates the lane's steps by `by` within its length: positive moves them later.
    pub fn shift(data: &mut PatternData, lane: Lane, by: i32) {
        let length = data.length(lane);
        let row = &mut data.steps[lane.index()][..length];
        let by = by.rem_euclid(length as i32) as usize;
        row.rotate_right(by);
    }

    /// Fills the lane with random values that suit it: about half the steps on, pitches in
    /// the scale within an octave of the root, louder downbeats, mostly short gates, few
    /// ratchets and ties.
    pub fn randomize(
        data: &mut PatternData,
        lane: Lane,
        scale: crate::scale::Scale,
        rng: &mut Rng,
    ) {
        for step in 0..MAX_STEPS {
            let value = match lane {
                Lane::On => u8::from(rng.below(100) < if step % 4 == 0 { 80 } else { 45 }),
                Lane::Pitch => {
                    let pitch = rng.below(25) as i32 - 12;
                    pitch_to_raw(scale.quantize(0, pitch))
                }
                Lane::Velocity => (if step % 4 == 0 { 100 } else { 60 } + rng.below(28)) as u8,
                Lane::Gate => [25, 40, 50, 50, 75, 90][rng.below(6) as usize],
                Lane::Probability => [100, 100, 100, 75, 50][rng.below(5) as usize],
                Lane::Ratchet => [1, 1, 1, 1, 1, 2, 2, 3, 4][rng.below(9) as usize],
                Lane::Tie => u8::from(rng.below(100) < 12),
            };
            data.set(lane, step, value);
        }
    }
}

/// The bank as it's saved: plain lists, so old sessions still load if the lane count or the
/// number of steps grows.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct SavedBank {
    pub patterns: Vec<SavedPattern>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
pub struct SavedPattern {
    /// One list of step values per lane, in [`Lane::ALL`] order.
    pub lanes: Vec<Vec<u8>>,
    pub lengths: Vec<u8>,
}

impl PatternBank {
    pub fn save(&self) -> SavedBank {
        SavedBank {
            patterns: (0..PATTERNS)
                .map(|pattern| {
                    let data = self.load(pattern);
                    SavedPattern {
                        lanes: data.steps.iter().map(|row| row.to_vec()).collect(),
                        lengths: data.lengths.to_vec(),
                    }
                })
                .collect(),
        }
    }

    /// Restores a saved bank. Values it doesn't have keep their defaults.
    pub fn restore(&self, saved: &SavedBank) {
        for (pattern, saved) in saved.patterns.iter().take(PATTERNS).enumerate() {
            let mut data = PatternData::default();
            for (lane, row) in Lane::ALL.iter().zip(&saved.lanes) {
                for (step, &value) in row.iter().take(MAX_STEPS).enumerate() {
                    data.set(*lane, step, value);
                }
            }
            for (lane, &length) in Lane::ALL.iter().zip(&saved.lengths) {
                data.set_length(*lane, length as usize);
            }
            self.store(pattern, &data);
        }
    }
}

impl<'a> PersistentField<'a, SavedBank> for PatternBank {
    fn set(&self, new_value: SavedBank) {
        self.restore(&new_value);
    }

    fn map<F, R>(&self, f: F) -> R
    where
        F: Fn(&SavedBank) -> R,
    {
        f(&self.save())
    }
}

#[cfg(test)]
mod tests {
    use super::tools::*;
    use super::*;

    #[test]
    fn saving_and_restoring_keeps_every_step() {
        let bank = PatternBank::default();
        let mut rng = Rng::new(7);
        for pattern in 0..PATTERNS {
            let mut data = PatternData::default();
            for lane in Lane::ALL {
                randomize(&mut data, lane, crate::scale::Scale::Major, &mut rng);
                data.set_length(lane, 1 + rng.below(64) as usize);
            }
            bank.store(pattern, &data);
        }
        let restored = PatternBank::default();
        restored.restore(&bank.save());
        for pattern in 0..PATTERNS {
            assert_eq!(restored.load(pattern), bank.load(pattern));
        }
    }

    #[test]
    fn restoring_a_short_save_keeps_defaults_and_clamps() {
        let bank = PatternBank::default();
        bank.restore(&SavedBank {
            patterns: vec![SavedPattern {
                lanes: vec![vec![1, 0, 1], vec![255]],
                lengths: vec![0, 200],
            }],
        });
        let data = bank.load(0);
        assert_eq!(&data.steps[Lane::On.index()][..4], &[1, 0, 1, 0]);
        assert_eq!(raw_to_pitch(data.get(Lane::Pitch, 0)), PITCH_RANGE);
        assert_eq!(data.length(Lane::On), 1);
        assert_eq!(data.length(Lane::Pitch), MAX_STEPS);
        assert_eq!(data.length(Lane::Velocity), 16);
    }

    #[test]
    fn shift_rotates_within_the_lane_length() {
        let mut data = PatternData::default();
        data.set_length(Lane::On, 4);
        data.set(Lane::On, 0, 1);
        data.set(Lane::On, 5, 1); // past the length, so it stays put
        shift(&mut data, Lane::On, 1);
        assert_eq!(&data.steps[0][..6], &[0, 1, 0, 0, 0, 1]);
        shift(&mut data, Lane::On, -2);
        assert_eq!(&data.steps[0][..6], &[0, 0, 0, 1, 0, 1]);
    }

    #[test]
    fn clear_restores_defaults() {
        let mut data = PatternData::default();
        randomize(
            &mut data,
            Lane::Velocity,
            crate::scale::Scale::Chromatic,
            &mut Rng::new(1),
        );
        clear(&mut data, Lane::Velocity);
        assert!(data.steps[Lane::Velocity.index()].iter().all(|&v| v == 100));
    }

    #[test]
    fn randomized_values_stay_in_range_and_in_scale() {
        let mut rng = Rng::new(3);
        let mut data = PatternData::default();
        for lane in Lane::ALL {
            randomize(
                &mut data,
                lane,
                crate::scale::Scale::MinorPentatonic,
                &mut rng,
            );
            let (min, max) = lane.range();
            assert!(data.steps[lane.index()]
                .iter()
                .all(|v| (min..=max).contains(v)));
        }
        for &raw in &data.steps[Lane::Pitch.index()] {
            assert!(crate::scale::Scale::MinorPentatonic.contains(0, raw_to_pitch(raw)));
        }
    }
}

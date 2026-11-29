//! The sequencer: turns the host's transport and a pattern into timed note-ons and note-offs.
//!
//! Steps are locked to the song position (ADR 0003): step `n` starts at `n` times the step
//! length in beats, plus the swing for odd steps. Each block finds the steps that start inside
//! it and places them on the exact sample. Note-offs are kept as positions in beats until they
//! fall inside a block, and every note that was started is in that list until its note-off is
//! sent, so stopping, jumping or changing pattern can always release everything (ADR 0005).

use crate::pattern::{raw_to_pitch, tools::mix, Lane, PatternData, LANES};
use crate::scale::Scale;
use nice_plug::prelude::Enum;

/// The most notes waiting for their note-off at once. Gates are at most a step long, so a
/// handful is the most a pattern can have; a full list releases its oldest note early.
pub const MAX_PENDING: usize = 64;
/// The most events one block can produce.
pub const MAX_EVENTS: usize = 1024;
/// A transport position this far (in beats) from where the last block ended counts as a jump:
/// a loop, a click on the timeline or a scrub.
pub const JUMP_TOLERANCE_BEATS: f64 = 1e-3;
/// Allows for rounding when deciding which sample an event lands on.
const SAMPLE_EPSILON: f64 = 1e-6;

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rate {
    #[id = "1/4"]
    #[name = "1/4"]
    Quarter,
    #[id = "1/4t"]
    #[name = "1/4 T"]
    QuarterTriplet,
    #[id = "1/4d"]
    #[name = "1/4 D"]
    QuarterDotted,
    #[id = "1/8"]
    #[name = "1/8"]
    Eighth,
    #[id = "1/8t"]
    #[name = "1/8 T"]
    EighthTriplet,
    #[id = "1/8d"]
    #[name = "1/8 D"]
    EighthDotted,
    #[id = "1/16"]
    #[name = "1/16"]
    Sixteenth,
    #[id = "1/16t"]
    #[name = "1/16 T"]
    SixteenthTriplet,
    #[id = "1/16d"]
    #[name = "1/16 D"]
    SixteenthDotted,
    #[id = "1/32"]
    #[name = "1/32"]
    ThirtySecond,
    #[id = "1/32t"]
    #[name = "1/32 T"]
    ThirtySecondTriplet,
    #[id = "1/32d"]
    #[name = "1/32 D"]
    ThirtySecondDotted,
}

impl Rate {
    /// The length of a step in quarter notes.
    pub fn beats(self) -> f64 {
        let (straight, kind) = match self {
            Rate::Quarter => (1.0, 0),
            Rate::QuarterTriplet => (1.0, 1),
            Rate::QuarterDotted => (1.0, 2),
            Rate::Eighth => (0.5, 0),
            Rate::EighthTriplet => (0.5, 1),
            Rate::EighthDotted => (0.5, 2),
            Rate::Sixteenth => (0.25, 0),
            Rate::SixteenthTriplet => (0.25, 1),
            Rate::SixteenthDotted => (0.25, 2),
            Rate::ThirtySecond => (0.125, 0),
            Rate::ThirtySecondTriplet => (0.125, 1),
            Rate::ThirtySecondDotted => (0.125, 2),
        };
        match kind {
            1 => straight * 2.0 / 3.0,
            2 => straight * 1.5,
            _ => straight,
        }
    }
}

#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    #[id = "forward"]
    Forward,
    #[id = "reverse"]
    Reverse,
    #[id = "ping-pong"]
    #[name = "Ping-pong"]
    PingPong,
    #[id = "random"]
    Random,
}

/// Which step of a lane of `length` steps plays on the song's step `n`.
pub fn lane_step(direction: Direction, n: i64, length: usize, seed: u32) -> usize {
    let length = length.max(1) as i64;
    let i = match direction {
        Direction::Forward => n.rem_euclid(length),
        Direction::Reverse => length - 1 - n.rem_euclid(length),
        Direction::PingPong if length == 1 => 0,
        Direction::PingPong => {
            let p = n.rem_euclid(2 * length - 2);
            if p < length {
                p
            } else {
                2 * length - 2 - p
            }
        }
        // The same step for every lane of the same length, so equal lanes stay together.
        Direction::Random => (hash(seed, n, 1) % length as u64) as i64,
    };
    i as usize
}

/// A number that depends only on the seed, the song's step and what it's for. Chance and
/// the random direction use it, so a pattern plays the same way every time from the same
/// song position.
fn hash(seed: u32, n: i64, purpose: u64) -> u64 {
    mix(mix((seed as u64) << 8 ^ purpose) ^ n as u64)
}

/// What the host's transport says at the start of the stretch of samples being processed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Timeline {
    pub playing: bool,
    /// Beats per minute. The sequencer assumes 120 when the host doesn't say.
    pub tempo: Option<f64>,
    /// The song position in quarter notes. Without one, the sequencer counts from where
    /// playback started.
    pub pos_beats: Option<f64>,
    pub sample_rate: f32,
}

/// The settings that apply to a whole block.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settings {
    pub rate: Rate,
    /// From 0.5 (straight) to 0.75: where the second step of each pair starts, as a fraction
    /// of the pair.
    pub swing: f64,
    pub direction: Direction,
    pub seed: u32,
    /// The MIDI note a step with a pitch of 0 plays, and the key the scale is built on.
    pub root: i32,
    pub scale: Scale,
    /// Semitones added after quantizing, from the MIDI keyboard.
    pub transpose: i32,
    /// MIDI channel, 0 to 15.
    pub channel: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            rate: Rate::Sixteenth,
            swing: 0.5,
            direction: Direction::Forward,
            seed: 1,
            root: 60,
            scale: Scale::Chromatic,
            transpose: 0,
            channel: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    NoteOn {
        timing: u32,
        note: u8,
        velocity: u8,
        channel: u8,
    },
    NoteOff {
        timing: u32,
        note: u8,
        channel: u8,
    },
}

impl Event {
    pub fn timing(&self) -> u32 {
        match *self {
            Event::NoteOn { timing, .. } | Event::NoteOff { timing, .. } => timing,
        }
    }
}

/// A note that is sounding, and when it ends.
#[derive(Debug, Clone, Copy, Default)]
struct Pending {
    note: u8,
    channel: u8,
    end_beat: f64,
    /// Tied into the next step: the next step continues it if it plays the same note, or
    /// starts its note before this one ends (legato) if not.
    tied: bool,
}

/// The order of events on the same sample: note-offs first so a repeated note restarts
/// cleanly, then note-ons, then the end of tied notes so a change of pitch overlaps.
fn order(event: &Event, tied_off: bool) -> u8 {
    match event {
        Event::NoteOff { .. } if tied_off => 2,
        Event::NoteOff { .. } => 0,
        Event::NoteOn { .. } => 1,
    }
}

/// The step of a lane playing at each moment, for the editor's playheads.
pub type Playheads = [usize; LANES];

pub struct Sequencer {
    pending: [Pending; MAX_PENDING],
    pending_len: usize,
    events: [(Event, u8); MAX_EVENTS],
    events_len: usize,
    was_playing: bool,
    /// Where the last stretch ended, in beats, to tell a jump from continuous playback.
    expected_pos: Option<f64>,
    /// The latest note start already handled, so a step on a block boundary plays once.
    last_hit_beat: f64,
    playheads: Playheads,
    /// The song's step of the playheads, or `None` while stopped.
    current_step: Option<i64>,
}

impl Default for Sequencer {
    fn default() -> Self {
        Self {
            pending: [Pending::default(); MAX_PENDING],
            pending_len: 0,
            events: [(
                Event::NoteOff {
                    timing: 0,
                    note: 0,
                    channel: 0,
                },
                0,
            ); MAX_EVENTS],
            events_len: 0,
            was_playing: false,
            expected_pos: None,
            last_hit_beat: f64::NEG_INFINITY,
            playheads: [0; LANES],
            current_step: None,
        }
    }
}

/// Where the song's step `n` starts, in beats.
pub fn step_start(n: i64, step: f64, swing: f64) -> f64 {
    let offset = if n.rem_euclid(2) == 1 {
        (2.0 * swing - 1.0) * step
    } else {
        0.0
    };
    n as f64 * step + offset
}

impl Sequencer {
    /// Starts a block: forgets the previous block's events.
    pub fn begin_block(&mut self) {
        self.events_len = 0;
    }

    /// The block's events, in time order. Call after the last [`Sequencer::run`] of a block.
    pub fn events(&mut self) -> impl Iterator<Item = Event> + '_ {
        // Insertion sort: stable, allocation-free and fast on the nearly sorted list.
        let events = &mut self.events[..self.events_len];
        for i in 1..events.len() {
            let mut j = i;
            while j > 0
                && (events[j - 1].0.timing(), events[j - 1].1) > (events[j].0.timing(), events[j].1)
            {
                events.swap(j - 1, j);
                j -= 1;
            }
        }
        events.iter().map(|(event, _)| *event)
    }

    pub fn playheads(&self) -> Option<(i64, Playheads)> {
        self.current_step.map(|n| (n, self.playheads))
    }

    /// How many notes are sounding.
    pub fn sounding(&self) -> usize {
        self.pending_len
    }

    fn push(&mut self, event: Event, order: u8) {
        if self.events_len < MAX_EVENTS {
            self.events[self.events_len] = (event, order);
            self.events_len += 1;
        }
    }

    fn remove_pending(&mut self, i: usize) {
        self.pending.copy_within(i + 1..self.pending_len, i);
        self.pending_len -= 1;
    }

    /// Ends every sounding note at `timing`: on stop, on a jump, on a pattern change, on
    /// bypass and when the plugin is reset.
    pub fn all_notes_off(&mut self, timing: u32) {
        for i in 0..self.pending_len {
            let p = self.pending[i];
            self.push(
                Event::NoteOff {
                    timing,
                    note: p.note,
                    channel: p.channel,
                },
                0,
            );
        }
        self.pending_len = 0;
    }

    /// Stops as if the transport had stopped: releases every note, and the next block that
    /// plays starts afresh.
    pub fn stop(&mut self, timing: u32) {
        self.all_notes_off(timing);
        self.was_playing = false;
        self.expected_pos = None;
        self.current_step = None;
    }

    /// Sends the note-offs of notes ending before the sample `before` of the stretch. At a
    /// step (`at_step`), notes ending exactly there end too, except tied notes: the step may
    /// continue them, or they end just after its note starts.
    fn release_until(&mut self, p0: f64, spb: f64, offset: u32, before: i64, at_step: bool) {
        let mut i = 0;
        while i < self.pending_len {
            let p = self.pending[i];
            let end = sample_of(p.end_beat, p0, spb);
            if end < before || (at_step && end == before && !p.tied) {
                let timing = offset + end.max(0) as u32;
                self.push(
                    Event::NoteOff {
                        timing,
                        note: p.note,
                        channel: p.channel,
                    },
                    order_tied(p.tied),
                );
                self.remove_pending(i);
            } else {
                i += 1;
            }
        }
    }

    /// Processes `len` samples that start `offset` samples into the block, with the
    /// transport as it is at that first sample.
    pub fn run(
        &mut self,
        timeline: &Timeline,
        offset: u32,
        len: u32,
        settings: &Settings,
        pattern: &PatternData,
    ) {
        if !timeline.playing {
            if self.was_playing || self.pending_len > 0 {
                self.stop(offset);
            }
            return;
        }
        let tempo = timeline.tempo.filter(|t| *t > 0.0).unwrap_or(120.0);
        let spb = timeline.sample_rate as f64 * 60.0 / tempo;
        let p0 = match timeline.pos_beats {
            Some(pos) => pos,
            None if self.was_playing => self.expected_pos.unwrap_or(0.0),
            None => 0.0,
        };
        let continuous = self.was_playing
            && self
                .expected_pos
                .is_some_and(|e| (p0 - e).abs() <= JUMP_TOLERANCE_BEATS);
        if !continuous {
            // Started, or jumped: nothing that was playing belongs where we are now.
            self.all_notes_off(offset);
            self.last_hit_beat = f64::NEG_INFINITY;
        }
        self.was_playing = true;
        let p1 = p0 + len as f64 / spb;
        self.expected_pos = Some(p1);

        let step = settings.rate.beats();
        let swing = settings.swing.clamp(0.5, 0.75);
        let first = (p0 / step).floor() as i64 - 1;
        let last = (p1 / step).floor() as i64;
        for n in first..=last {
            let start = step_start(n, step, swing);
            let next = step_start(n + 1, step, swing);
            if start >= p1 {
                break;
            }
            let at = |lane: Lane| {
                pattern.get(
                    lane,
                    lane_step(settings.direction, n, pattern.length(lane), settings.seed),
                )
            };
            let ratchets = at(Lane::Ratchet).max(1) as i64;
            let hit_len = (next - start) / ratchets as f64;
            for k in 0..ratchets {
                let hit = start + hit_len * k as f64;
                let sample = sample_of(hit, p0, spb);
                if hit <= self.last_hit_beat || sample < 0 || sample >= len as i64 {
                    continue;
                }
                self.last_hit_beat = hit;
                if k == 0 {
                    self.current_step = Some(n);
                    for lane in Lane::ALL {
                        self.playheads[lane.index()] =
                            lane_step(settings.direction, n, pattern.length(lane), settings.seed);
                    }
                }
                self.release_until(p0, spb, offset, sample, true);

                let chance = at(Lane::Probability) as u64;
                let plays = at(Lane::On) != 0 && hash(settings.seed, n, 2) % 100 < chance;
                let note = settings
                    .scale
                    .quantize(settings.root, settings.root + raw_to_pitch(at(Lane::Pitch)))
                    + settings.transpose;
                if !plays || !(0..=127).contains(&note) {
                    continue;
                }
                let note = note as u8;
                let tied = at(Lane::Tie) != 0 && k == ratchets - 1;
                let end_beat = if tied {
                    next
                } else {
                    hit + hit_len * at(Lane::Gate) as f64 / 100.0
                };
                self.play(
                    Pending {
                        note,
                        channel: settings.channel,
                        end_beat,
                        tied,
                    },
                    at(Lane::Velocity),
                    sample,
                    p0,
                    spb,
                    offset,
                );
            }
        }
        self.release_until(p0, spb, offset, len as i64, false);
    }

    fn play(&mut self, new: Pending, velocity: u8, sample: i64, p0: f64, spb: f64, offset: u32) {
        let timing = offset + sample as u32;
        let same = (0..self.pending_len)
            .find(|&i| self.pending[i].note == new.note && self.pending[i].channel == new.channel);
        if let Some(i) = same {
            let old = self.pending[i];
            if old.tied && sample_of(old.end_beat, p0, spb) == sample {
                // A tie into the same note: keep it sounding, with this step's length.
                self.pending[i].end_beat = new.end_beat;
                self.pending[i].tied = new.tied;
                return;
            }
            self.push(
                Event::NoteOff {
                    timing,
                    note: old.note,
                    channel: old.channel,
                },
                0,
            );
            self.remove_pending(i);
        }
        if self.pending_len == MAX_PENDING {
            let oldest = self.pending[0];
            self.push(
                Event::NoteOff {
                    timing,
                    note: oldest.note,
                    channel: oldest.channel,
                },
                0,
            );
            self.remove_pending(0);
        }
        self.push(
            Event::NoteOn {
                timing,
                note: new.note,
                velocity,
                channel: new.channel,
            },
            1,
        );
        self.pending[self.pending_len] = new;
        self.pending_len += 1;
    }
}

fn order_tied(tied: bool) -> u8 {
    order(
        &Event::NoteOff {
            timing: 0,
            note: 0,
            channel: 0,
        },
        tied,
    )
}

/// The first sample at or after `beat`, counted from the stretch starting at `p0`.
fn sample_of(beat: f64, p0: f64, spb: f64) -> i64 {
    ((beat - p0) * spb - SAMPLE_EPSILON).ceil() as i64
}

#[cfg(test)]
mod tests;

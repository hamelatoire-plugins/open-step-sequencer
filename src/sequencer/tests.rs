use super::*;
use crate::pattern::{pitch_to_raw, MAX_STEPS};
use std::collections::HashMap;

/// An event at an absolute sample from the start of playback.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct At {
    sample: u64,
    event: Event,
}

/// Plays the pattern from `start_beat` for `total` samples in blocks of `block`, then stops,
/// and returns every event with its sample.
struct Run {
    sample_rate: f32,
    tempo: f64,
    block: u32,
}

impl Run {
    fn new(sample_rate: f32, tempo: f64, block: u32) -> Self {
        Self {
            sample_rate,
            tempo,
            block,
        }
    }

    fn spb(&self) -> f64 {
        self.sample_rate as f64 * 60.0 / self.tempo
    }

    #[allow(clippy::too_many_arguments)]
    fn play(
        &self,
        seq: &mut Sequencer,
        settings: &Settings,
        pattern: &PatternData,
        start_beat: f64,
        total: u64,
        out: &mut Vec<At>,
        base: u64,
    ) {
        let mut done = 0;
        while done < total {
            let len = (total - done).min(self.block as u64) as u32;
            let timeline = Timeline {
                playing: true,
                tempo: Some(self.tempo),
                pos_beats: Some(start_beat + done as f64 / self.spb()),
                sample_rate: self.sample_rate,
            };
            seq.begin_block();
            seq.run(&timeline, 0, len, settings, pattern);
            out.extend(seq.events().map(|event| At {
                sample: base + done + event.timing() as u64,
                event,
            }));
            done += len as u64;
        }
    }

    fn stop(&self, seq: &mut Sequencer, out: &mut Vec<At>, at: u64) {
        let timeline = Timeline {
            playing: false,
            tempo: Some(self.tempo),
            pos_beats: None,
            sample_rate: self.sample_rate,
        };
        seq.begin_block();
        seq.run(
            &timeline,
            0,
            self.block,
            &Settings::default(),
            &PatternData::default(),
        );
        out.extend(seq.events().map(|event| At {
            sample: at + event.timing() as u64,
            event,
        }));
    }

    /// Plays from the song's start, then stops.
    fn events(&self, settings: &Settings, pattern: &PatternData, total: u64) -> Vec<At> {
        let mut seq = Sequencer::default();
        let mut out = Vec::new();
        self.play(&mut seq, settings, pattern, 0.0, total, &mut out, 0);
        self.stop(&mut seq, &mut out, total);
        out
    }
}

fn all_on(length: usize) -> PatternData {
    let mut pattern = PatternData::default();
    for lane in Lane::ALL {
        pattern.set_length(lane, length);
    }
    for step in 0..MAX_STEPS {
        pattern.set(Lane::On, step, 1);
    }
    pattern
}

fn ons(events: &[At]) -> Vec<(u64, u8)> {
    events
        .iter()
        .filter_map(|at| match at.event {
            Event::NoteOn { note, .. } => Some((at.sample, note)),
            _ => None,
        })
        .collect()
}

fn offs(events: &[At]) -> Vec<(u64, u8)> {
    events
        .iter()
        .filter_map(|at| match at.event {
            Event::NoteOff { note, .. } => Some((at.sample, note)),
            _ => None,
        })
        .collect()
}

/// Checks that every note-on is matched by a later note-off, that a note never starts while
/// the same note is still sounding, and that nothing is sounding at the end.
fn assert_no_hanging_notes(events: &[At]) {
    let mut sounding: HashMap<(u8, u8), u64> = HashMap::new();
    let mut last = 0;
    for at in events {
        assert!(at.sample >= last, "events out of order at {at:?}");
        last = at.sample;
        match at.event {
            Event::NoteOn { note, channel, .. } => {
                assert!(
                    sounding.insert((note, channel), at.sample).is_none(),
                    "note {note} started twice at {}",
                    at.sample
                );
            }
            Event::NoteOff { note, channel, .. } => {
                assert!(
                    sounding.remove(&(note, channel)).is_some(),
                    "note-off for silent note {note} at {}",
                    at.sample
                );
            }
        }
    }
    assert!(sounding.is_empty(), "notes left hanging: {sounding:?}");
}

/// The sample a beat falls on: the first sample at or after it.
fn sample_at(beat: f64, spb: f64) -> u64 {
    (beat * spb - 1e-6).ceil() as u64
}

#[test]
fn steps_land_on_the_exact_sample_at_any_tempo_rate_and_block_size() {
    for sample_rate in [44_100.0, 48_000.0, 96_000.0] {
        for tempo in [60.0, 97.3, 120.0, 174.0] {
            for block in [1, 64, 441, 512, 4096] {
                for rate in [
                    Rate::Sixteenth,
                    Rate::EighthTriplet,
                    Rate::SixteenthDotted,
                    Rate::ThirtySecond,
                    Rate::Quarter,
                ] {
                    let run = Run::new(sample_rate, tempo, block);
                    let settings = Settings {
                        rate,
                        ..Settings::default()
                    };
                    let total = (sample_rate * 4.0) as u64;
                    let events = run.events(&settings, &all_on(16), total);
                    let step = rate.beats();
                    let expected: Vec<u64> = (0..)
                        .map(|n| sample_at(n as f64 * step, run.spb()))
                        .take_while(|&s| s < total)
                        .collect();
                    let got: Vec<u64> = ons(&events).iter().map(|&(s, _)| s).collect();
                    assert_eq!(
                        got, expected,
                        "{sample_rate} Hz, {tempo} BPM, blocks of {block}, {rate:?}"
                    );
                    assert_no_hanging_notes(&events);
                }
            }
        }
    }
}

#[test]
fn rates_have_the_right_lengths() {
    assert_eq!(Rate::Quarter.beats(), 1.0);
    assert_eq!(Rate::Sixteenth.beats(), 0.25);
    assert!((Rate::EighthTriplet.beats() - 1.0 / 3.0).abs() < 1e-12);
    assert_eq!(Rate::EighthDotted.beats(), 0.75);
    assert_eq!(Rate::ThirtySecond.beats(), 0.125);
    assert!((Rate::ThirtySecondTriplet.beats() - 1.0 / 12.0).abs() < 1e-12);
}

#[test]
fn swing_delays_every_second_step() {
    for swing in [0.5, 0.6, 2.0 / 3.0, 0.75] {
        let run = Run::new(48_000.0, 120.0, 256);
        let settings = Settings {
            swing,
            ..Settings::default()
        };
        let events = run.events(&settings, &all_on(16), 48_000);
        let got = ons(&events);
        let step = 0.25;
        for (n, &(sample, _)) in got.iter().enumerate() {
            let beat = n as f64 * step
                + if n % 2 == 1 {
                    (2.0 * swing - 1.0) * step
                } else {
                    0.0
                };
            assert_eq!(
                sample,
                sample_at(beat, run.spb()),
                "swing {swing}, step {n}"
            );
        }
        // 120 BPM: a sixteenth is 6000 samples, so at 2/3 the off-beat moves by 2000.
        if swing == 2.0 / 3.0 {
            assert_eq!(got[1].0, 8000);
        }
        assert_no_hanging_notes(&events);
    }
}

#[test]
fn gate_sets_how_long_each_note_lasts() {
    let run = Run::new(48_000.0, 120.0, 300);
    for gate in [1u8, 25, 50, 100] {
        let mut pattern = all_on(16);
        for step in 0..MAX_STEPS {
            pattern.set(Lane::Gate, step, gate);
        }
        let events = run.events(&Settings::default(), &pattern, 48_000);
        let (on, off) = (ons(&events), offs(&events));
        assert_eq!(on.len(), off.len());
        for (a, b) in on.iter().zip(&off) {
            // A sixteenth at 120 BPM is 6000 samples.
            assert_eq!(b.0 - a.0, 6000 * gate as u64 / 100, "gate {gate}%");
        }
        assert_no_hanging_notes(&events);
    }
}

#[test]
fn a_tie_to_the_same_note_holds_it() {
    let run = Run::new(48_000.0, 120.0, 128);
    let mut pattern = all_on(4);
    pattern.set(Lane::Tie, 0, 1);
    pattern.set(Lane::Tie, 1, 1);
    // Steps 0, 1 and 2 are one note: one note-on, ending at step 2's half gate.
    let events = run.events(&Settings::default(), &pattern, 24_000);
    assert_eq!(ons(&events), vec![(0, 60), (18_000, 60)]);
    assert_eq!(offs(&events)[0], (15_000, 60));
    assert_no_hanging_notes(&events);
}

#[test]
fn a_tie_to_another_note_overlaps_it() {
    let run = Run::new(48_000.0, 120.0, 128);
    let mut pattern = all_on(2);
    pattern.set(Lane::Tie, 0, 1);
    pattern.set(Lane::Pitch, 1, pitch_to_raw(5));
    let events = run.events(&Settings::default(), &pattern, 6000 * 2);
    // Legato: the next note starts on the same sample, before the tied note ends.
    let firsts: Vec<_> = events
        .iter()
        .take(3)
        .map(|at| (at.sample, at.event))
        .collect();
    assert_eq!(
        firsts,
        vec![
            (
                0,
                Event::NoteOn {
                    timing: 0,
                    note: 60,
                    velocity: 100,
                    channel: 0
                }
            ),
            (
                6000,
                Event::NoteOn {
                    timing: 6000 % 128,
                    note: 65,
                    velocity: 100,
                    channel: 0
                }
            ),
            (
                6000,
                Event::NoteOff {
                    timing: 6000 % 128,
                    note: 60,
                    channel: 0
                }
            ),
        ]
    );
    assert_no_hanging_notes(&events);
}

#[test]
fn a_tie_into_a_silent_step_lasts_the_whole_step() {
    let run = Run::new(48_000.0, 120.0, 1000);
    let mut pattern = all_on(2);
    pattern.set(Lane::Tie, 0, 1);
    pattern.set(Lane::On, 1, 0);
    let events = run.events(&Settings::default(), &pattern, 12_000);
    assert_eq!(ons(&events), vec![(0, 60)]);
    assert_eq!(offs(&events), vec![(6000, 60)]);
}

#[test]
fn ratchets_split_the_step() {
    let run = Run::new(48_000.0, 120.0, 512);
    let mut pattern = all_on(1);
    pattern.set(Lane::Ratchet, 0, 4);
    let events = run.events(&Settings::default(), &pattern, 12_000);
    let starts: Vec<u64> = ons(&events).iter().map(|&(s, _)| s).collect();
    assert_eq!(starts, vec![0, 1500, 3000, 4500, 6000, 7500, 9000, 10_500]);
    // Each repeat has half of its quarter of the step.
    assert_eq!(offs(&events)[0], (750, 60));
    assert_no_hanging_notes(&events);
}

#[test]
fn pitch_uses_the_root_the_scale_and_the_transpose() {
    let run = Run::new(48_000.0, 120.0, 512);
    let mut pattern = all_on(4);
    for (step, pitch) in [0, 1, 6, -1].into_iter().enumerate() {
        pattern.set(Lane::Pitch, step, pitch_to_raw(pitch));
    }
    let settings = Settings {
        root: 62,
        scale: Scale::Major,
        transpose: 12,
        ..Settings::default()
    };
    let events = run.events(&settings, &pattern, 24_000);
    // D major: D, D# -> D, G# -> G, C# stays.
    let notes: Vec<u8> = ons(&events).iter().map(|&(_, n)| n).collect();
    assert_eq!(notes, vec![74, 74, 79, 73]);
}

#[test]
fn chance_is_the_same_on_every_run_with_the_same_seed() {
    let mut pattern = all_on(16);
    for step in 0..MAX_STEPS {
        pattern.set(Lane::Probability, step, 50);
    }
    let settings = Settings {
        seed: 42,
        ..Settings::default()
    };
    let total = 48_000 * 20;
    let a = Run::new(48_000.0, 120.0, 512).events(&settings, &pattern, total);
    let b = Run::new(48_000.0, 120.0, 37).events(&settings, &pattern, total);
    assert_eq!(ons(&a), ons(&b), "the block size changed what played");
    let other = Run::new(48_000.0, 120.0, 512).events(
        &Settings {
            seed: 43,
            ..settings
        },
        &pattern,
        total,
    );
    assert_ne!(ons(&a), ons(&other), "another seed should play differently");
    // 160 steps at 50%: close to half of them.
    let played = ons(&a).len();
    assert!((60..=100).contains(&played), "{played} of 160 steps played");

    for chance in [0, 100] {
        for step in 0..MAX_STEPS {
            pattern.set(Lane::Probability, step, chance);
        }
        let events = Run::new(48_000.0, 120.0, 512).events(&settings, &pattern, 48_000);
        assert_eq!(ons(&events).len(), if chance == 0 { 0 } else { 8 });
    }
}

#[test]
fn chance_depends_on_the_song_position_not_on_where_playback_started() {
    let mut pattern = all_on(16);
    for step in 0..MAX_STEPS {
        pattern.set(Lane::Probability, step, 50);
    }
    let settings = Settings::default();
    let run = Run::new(48_000.0, 120.0, 256);
    let from_start = run.events(&settings, &pattern, 48_000 * 4);
    let mut seq = Sequencer::default();
    let mut later = Vec::new();
    // Start at beat 4, which is sample 96 000.
    run.play(
        &mut seq,
        &settings,
        &pattern,
        4.0,
        48_000 * 2,
        &mut later,
        96_000,
    );
    let tail: Vec<_> = ons(&from_start)
        .into_iter()
        .filter(|&(s, _)| s >= 96_000)
        .collect();
    assert_eq!(ons(&later), tail);
}

#[test]
fn stopping_releases_every_note() {
    let mut pattern = all_on(4);
    for step in 0..4 {
        pattern.set(Lane::Gate, step, 100);
        pattern.set(Lane::Tie, step, u8::from(step % 2 == 0));
    }
    // Stop at many points, including mid-note and mid-tie.
    for total in (100..30_000).step_by(1_337) {
        let events = Run::new(44_100.0, 133.0, 64).events(&Settings::default(), &pattern, total);
        assert_no_hanging_notes(&events);
        if let Some(last_on) = ons(&events).last() {
            assert!(offs(&events)
                .iter()
                .any(|&(s, n)| n == last_on.1 && s >= last_on.0));
        }
    }
}

#[test]
fn a_jump_releases_notes_and_plays_from_the_new_position() {
    let run = Run::new(48_000.0, 120.0, 500);
    let mut pattern = all_on(4);
    for step in 0..4 {
        pattern.set(Lane::Gate, step, 100);
        pattern.set(Lane::Pitch, step, pitch_to_raw(step as i32));
    }
    let mut seq = Sequencer::default();
    let mut events = Vec::new();
    // Play 1.1 beats, as if looping back to beat 0 mid-note, then play on and stop.
    run.play(
        &mut seq,
        &Settings::default(),
        &pattern,
        0.0,
        26_500,
        &mut events,
        0,
    );
    assert_eq!(seq.sounding(), 1);
    run.play(
        &mut seq,
        &Settings::default(),
        &pattern,
        0.0,
        13_000,
        &mut events,
        26_500,
    );
    run.stop(&mut seq, &mut events, 39_500);
    assert_no_hanging_notes(&events);
    // The note sounding at the jump ends exactly there, and step 0 plays again at once.
    assert!(events.contains(&At {
        sample: 26_500,
        event: Event::NoteOff {
            timing: 0,
            note: 60,
            channel: 0
        }
    }));
    assert!(events.contains(&At {
        sample: 26_500,
        event: Event::NoteOn {
            timing: 0,
            note: 60,
            velocity: 100,
            channel: 0
        }
    }));

    // A jump forward, into the middle of a step, waits for the next step.
    let mut seq = Sequencer::default();
    let mut events = Vec::new();
    run.play(
        &mut seq,
        &Settings::default(),
        &pattern,
        0.0,
        1000,
        &mut events,
        0,
    );
    run.play(
        &mut seq,
        &Settings::default(),
        &pattern,
        10.1,
        6000,
        &mut events,
        1000,
    );
    run.stop(&mut seq, &mut events, 7000);
    assert_no_hanging_notes(&events);
    // Beat 10.25 is 0.15 beats (3600 samples) after the jump.
    assert_eq!(ons(&events), vec![(0, 60), (4600, 61)]);
}

#[test]
fn all_notes_off_releases_everything_at_once() {
    let run = Run::new(48_000.0, 120.0, 256);
    let mut pattern = all_on(4);
    pattern.set(Lane::Tie, 0, 1);
    let mut seq = Sequencer::default();
    let mut events = Vec::new();
    run.play(
        &mut seq,
        &Settings::default(),
        &pattern,
        0.0,
        3000,
        &mut events,
        0,
    );
    assert_eq!(seq.sounding(), 1);
    seq.begin_block();
    seq.all_notes_off(17);
    events.extend(seq.events().map(|event| At {
        sample: 3000 + event.timing() as u64,
        event,
    }));
    assert_eq!(seq.sounding(), 0);
    assert_no_hanging_notes(&events);
}

#[test]
fn a_new_channel_does_not_strand_notes_on_the_old_one() {
    let run = Run::new(48_000.0, 120.0, 1000);
    let mut pattern = all_on(4);
    pattern.set(Lane::Tie, 0, 1);
    let mut seq = Sequencer::default();
    let mut events = Vec::new();
    run.play(
        &mut seq,
        &Settings::default(),
        &pattern,
        0.0,
        5000,
        &mut events,
        0,
    );
    run.play(
        &mut seq,
        &Settings {
            channel: 9,
            ..Settings::default()
        },
        &pattern,
        5000.0 / run.spb(),
        20_000,
        &mut events,
        5000,
    );
    run.stop(&mut seq, &mut events, 25_000);
    assert_no_hanging_notes(&events);
    assert!(events.iter().any(|at| matches!(
        at.event,
        Event::NoteOff {
            note: 60,
            channel: 0,
            ..
        }
    )));
}

#[test]
fn lanes_of_different_lengths_drift_apart() {
    let run = Run::new(48_000.0, 120.0, 512);
    let mut pattern = all_on(3);
    pattern.set_length(Lane::Pitch, 4);
    for step in 0..4 {
        pattern.set(Lane::Pitch, step, pitch_to_raw(step as i32));
    }
    pattern.set(Lane::On, 2, 0);
    let events = run.events(&Settings::default(), &pattern, 6000 * 12);
    let played: Vec<u8> = ons(&events).iter().map(|&(_, n)| n - 60).collect();
    // Steps 2, 5, 8 and 11 are off; the pitch lane goes 0 1 2 3 0 1 2 3 ...
    assert_eq!(played, vec![0, 1, 3, 0, 2, 3, 1, 2]);
}

#[test]
fn directions_walk_the_lane() {
    let walk = |direction, length| {
        (0..8)
            .map(|n| lane_step(direction, n, length, 1))
            .collect::<Vec<_>>()
    };
    assert_eq!(walk(Direction::Forward, 3), vec![0, 1, 2, 0, 1, 2, 0, 1]);
    assert_eq!(walk(Direction::Reverse, 3), vec![2, 1, 0, 2, 1, 0, 2, 1]);
    assert_eq!(walk(Direction::PingPong, 4), vec![0, 1, 2, 3, 2, 1, 0, 1]);
    assert_eq!(walk(Direction::PingPong, 1), vec![0; 8]);
    let random = walk(Direction::Random, 16);
    assert!(random.iter().all(|&i| i < 16));
    assert_eq!(
        random,
        walk(Direction::Random, 16),
        "random steps must repeat with the seed"
    );
    assert_ne!(random, walk(Direction::Forward, 16));
}

#[test]
fn free_runs_when_the_host_gives_no_position() {
    let mut seq = Sequencer::default();
    let pattern = all_on(16);
    let mut starts = Vec::new();
    for block in 0..100u64 {
        let timeline = Timeline {
            playing: true,
            tempo: Some(120.0),
            pos_beats: None,
            sample_rate: 48_000.0,
        };
        seq.begin_block();
        seq.run(&timeline, 0, 480, &Settings::default(), &pattern);
        starts.extend(
            seq.events()
                .filter(|e| matches!(e, Event::NoteOn { .. }))
                .map(|e| block * 480 + e.timing() as u64),
        );
    }
    assert_eq!(
        starts,
        vec![0, 6000, 12_000, 18_000, 24_000, 30_000, 36_000, 42_000]
    );
}

#[test]
fn processing_never_allocates() {
    let mut seq = Sequencer::default();
    let mut pattern = all_on(7);
    pattern.set(Lane::Ratchet, 1, 8);
    pattern.set(Lane::Tie, 3, 1);
    let settings = Settings {
        rate: Rate::ThirtySecondTriplet,
        swing: 0.6,
        direction: Direction::Random,
        ..Settings::default()
    };
    nice_assert_no_alloc::assert_no_alloc(|| {
        let mut count = 0;
        for block in 0..2000u32 {
            let timeline = Timeline {
                playing: block % 500 != 499,
                tempo: Some(140.0),
                pos_beats: Some((block % 300) as f64 * 512.0 / (48_000.0 * 60.0 / 140.0)),
                sample_rate: 48_000.0,
            };
            seq.begin_block();
            seq.run(&timeline, 0, 256, &settings, &pattern);
            seq.run(&timeline, 256, 256, &settings, &pattern);
            count += seq.events().count();
        }
        assert!(count > 0);
    });
}

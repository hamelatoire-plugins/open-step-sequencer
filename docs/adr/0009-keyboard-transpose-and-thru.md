---
status: accepted (built)
---

# Keyboard transpose, and MIDI thru

With **MIDI transpose** on, a key played into the plugin transposes the pattern by its distance from the **Root**: with a C4 root, playing E4 moves the pattern up four semitones. The last key pressed counts and stays after it's let go (latched), so a clip of single notes can drive chord changes. The block is split at each key, so the next step after it plays with the new transpose, to the sample.

With **MIDI thru** on (the default), everything coming in goes out too, in time order with the sequencer's notes. Turn it off to keep the transposing keys from sounding. Bypass always passes MIDI through.

## Considered Options

- **Only playing while a key is held (an arpeggiator-style gate):** useful, but it's a different instrument; latching matches the usual sequencer transpose.
- **Transposing by scale degrees:** keeps the pattern in key, but surprises anyone playing a chromatic bass line. Semitones are added after the scale snap.

## Consequences

- Turning thru off sends note-offs for notes it had passed through and that are still held ([ADR 0005](0005-every-note-is-tracked-until-its-note-off.md)).
- Up to 16 held keys are remembered; transpose follows the last pressed.

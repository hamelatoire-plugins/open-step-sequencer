---
status: accepted (built)
---

# Every note is tracked until its note-off

A step sequencer that leaves a note hanging is unusable, so every note-on the sequencer sends goes into a list of sounding notes (note, channel, end in beats) and stays there until its note-off is sent. Whatever happens, the list can be emptied with a note-off for each entry:

- **Stop:** the first block with the transport stopped releases everything at its first sample.
- **Jumps and loops** ([ADR 0003](0003-steps-locked-to-the-song-position.md)): released at the block's first sample, before the new position's step plays.
- **Pattern change:** released at the first sample of the block where the Pattern parameter changed.
- **Bypass:** the bypass parameter is the host's bypass button, so the plugin still runs, treats it as a stop, and passes incoming MIDI through.
- **Reset** (the host reloading or reactivating the plugin): `reset()` can't send events, so the next block releases everything.
- **MIDI thru turned off:** notes passed through and still held get their note-off.

A note that would start while the same note on the same channel is sounding ends first, on the same sample, so a synth never receives two note-ons in a row for one key. Changing the MIDI channel doesn't strand notes, since each sounding note remembers its own channel.

## Considered Options

- **Sending "all notes off" (CC 123):** not every synth honours it, and it would also cut notes that MIDI thru passes from a keyboard.
- **Counting samples until each note-off:** breaks on tempo changes and jumps. Beats keep note lengths musical.

## Consequences

- Events in a block are sorted with note-offs before note-ons on the same sample, except the end of a tie into a different note, which comes after the new note-on so mono synths play it legato.
- `stopping_releases_every_note`, `a_jump_releases_notes_and_plays_from_the_new_position`, `all_notes_off_releases_everything_at_once` and `a_new_channel_does_not_strand_notes_on_the_old_one` check that every note-on has a note-off.

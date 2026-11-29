---
status: accepted (built)
---

# Independent lane lengths, ties and ratchets

Each lane has its own length from 1 to 64 steps. On the song's step `n`, a lane plays its own step for `n` and its length, in the pattern's **Direction** (forward, reverse, ping-pong or random). A 16-step rhythm under a 7-step melody makes a phrase that repeats after 112 steps.

- **Pitch** is semitones above or below the **Root** (±24), snapped to the nearest note of the **Scale** built on the root (halfway notes go down), then moved by the keyboard transpose ([ADR 0009](0009-keyboard-transpose-and-thru.md)). Notes outside 0 to 127 don't play.
- **Gate** is the note's length as a share of its step (1% to 100%).
- **Ratchet** repeats the note 1 to 8 times, evenly through the step; each repeat lasts the gate's share of its part of the step.
- **Tie** holds the step's note until the next step starts. If the next step plays the same note it carries on without a new note-on, with the next step's length; if it plays another note, that note starts first and the tied one ends on the same sample (legato); if it doesn't play, the tied note ends where it starts. With ratchets, only the last repeat is tied.

## Considered Options

- **One length for the whole pattern:** simpler, but polymetric patterns are what make a short pattern sound longer.
- **Gate above 100% for overlaps:** ties cover legato without notes of the same key overlapping.

## Consequences

- The grid shows as many steps as the longest lane; cells past a shorter lane's length are drawn dark.
- `a_tie_to_the_same_note_holds_it`, `a_tie_to_another_note_overlaps_it`, `a_tie_into_a_silent_step_lasts_the_whole_step`, `ratchets_split_the_step` and `lanes_of_different_lengths_drift_apart` cover them.

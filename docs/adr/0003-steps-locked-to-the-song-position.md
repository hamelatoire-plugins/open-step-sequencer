---
status: accepted (built)
---

# Steps are locked to the song position

The sequencer has no clock of its own. Step `n` starts at `n` times the step length in quarter notes (the **Rate**: 1/4 to 1/32, straight, triplet or dotted), and the step each lane plays is worked out from `n` and the lane's length. Every block, `src/sequencer.rs` lists the steps that start between the block's first beat and its last, and places each one on the first sample at or after its beat. Note-offs are kept as positions in beats too.

**Swing** (50% to 75%) moves every odd step later: at swing `s`, the second step of each pair starts at `s` of the pair, so 50% is straight and 66.7% is a triplet shuffle.

## Considered Options

- **Counting samples from when playback starts:** simple, but loops, jumps and tempo changes drift it away from the host's grid, and starting mid-song would start the pattern from its first step instead of where the song is.
- **Rounding each step to the nearest sample:** a step on a block boundary could then be placed in both blocks or in neither. Taking the first sample at or after the beat, plus remembering the last note started (`last_hit_beat`), plays each step exactly once whatever the block size.

## Consequences

- Loops and jumps need nothing special to stay in time: the next block's position decides which step plays. A pattern always lines up with bar 1 of the song.
- A position more than 0.001 beats away from where the last block ended counts as a jump, which releases every sounding note ([ADR 0005](0005-every-note-is-tracked-until-its-note-off.md)).
- Hosts that report no song position get one counted from where playback started.
- Tempo changes inside a block are followed at the next block.
- `steps_land_on_the_exact_sample_at_any_tempo_rate_and_block_size` checks the timing at three sample rates, four tempos, five block sizes and five rates.

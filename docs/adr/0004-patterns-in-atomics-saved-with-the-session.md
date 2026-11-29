---
status: accepted (built)
---

# Patterns live in atomics and are saved with the session

There are 8 patterns of 7 lanes (Steps, Pitch, Velocity, Gate, Chance, Ratchet, Tie) of up to 64 steps. That is far too many values to be host parameters, so they live in a `PatternBank` of `AtomicU8`s that the editor writes and the audio thread reads without a lock. At the start of every block the plugin copies the current pattern into a plain `PatternData`, which is what the sequencer and the tests use. The bank is a `#[persist]` field, saved with the host's session as plain lists so that adding lanes or steps later still loads old sessions.

Which pattern plays is the **Pattern** parameter (1 to 8), so it can be automated to switch patterns during a song.

## Considered Options

- **A parameter per step:** thousands of parameters swamp the host's automation lists.
- **A `Mutex` or `RwLock` around the patterns:** the audio thread could wait on the editor.
- **Copy-on-write snapshots swapped in with an atomic pointer:** lock-free too, but freeing the old snapshot on the audio thread would deallocate there, or need deferred reclamation. One byte per value needs neither.

## Consequences

- If the editor writes while the audio thread copies, one step can keep its old value for one block.
- Edits in the editor don't mark the session as changed in every host. Hosts still save the bank with the session.
- `saving_and_restoring_keeps_every_step` and `restoring_a_short_save_keeps_defaults_and_clamps` cover the saved format.

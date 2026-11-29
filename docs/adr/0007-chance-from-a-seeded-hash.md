---
status: accepted (built)
---

# Chance and random order come from a seeded hash of the step

A step with a **Chance** below 100% plays when a hash of the **Seed** and the song's step number, taken modulo 100, is below the chance. The **Random** direction picks each lane's step from a hash of the seed and the step number in the same way. The hash is SplitMix64's output function.

## Considered Options

- **A random number generator that advances on each step:** it plays differently depending on where playback started, so a bounce never matches what was heard.
- **A truly random source:** every playback would differ, which makes a part impossible to commit to.

## Consequences

- The same seed plays the same notes from the same song position every time, in every block size; another seed gives another variation. `chance_is_the_same_on_every_run_with_the_same_seed` and `chance_depends_on_the_song_position_not_on_where_playback_started` check both.
- Automating the Seed changes the variation per section.
- Lanes of the same length move together in Random direction, since they share the hash; lanes of other lengths take the same number modulo their own length.

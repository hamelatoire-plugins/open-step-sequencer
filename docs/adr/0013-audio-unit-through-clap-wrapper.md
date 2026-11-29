---
status: accepted (built)
---

# The Audio Unit is the CLAP wrapped by clap-wrapper

Logic only loads Audio Units, and nice-plug doesn't build them. On macOS, CI wraps the CLAP as an AUv2 `.component` with [clap-wrapper](https://github.com/free-audio/clap-wrapper), pinned to v0.18.0 like the other plugins, and embeds the CLAP inside it so the AU needs nothing else installed. `au/CMakeLists.txt` holds the AU's identity: a MIDI processor (`aumi`, [ADR 0006](0006-a-midi-effect-with-a-silent-output.md)) with manufacturer code `Hmlt` and subtype `Sseq`. CI runs Apple's `auval` on every macOS build.

## Considered Options

- **Writing the AU in Rust:** no maintained Rust AU framework exists.
- **AAX for Pro Tools:** left out, like the other plugins apart from Open Guitar Tuner: it needs Avid's SDK and PACE signing secrets in CI.

## Consequences

- Never change the type, manufacturer or subtype code: hosts save them in projects to find the plugin again.
- GarageBand doesn't load MIDI FX, so the AU is for Logic.
- A clap-wrapper upgrade can change how the AU behaves, so bump the pinned tag deliberately and check `auval` and Logic.

# Open Step Sequencer

A MIDI step sequencer synced to the host's transport (VST3 and CLAP, plus an Audio Unit MIDI processor on macOS) in Rust, built with nice-plug and egui. `README.md` covers the features, how to use and build it and the release process. `docs/adr/` records why things are the way they are: read the ADR before changing what it covers. An ADR marked `proposed` isn't built on `main`.

## Commands

```sh
cargo test --lib                                # sequencer tests with a simulated transport
cargo xtask bundle step_sequencer --release     # target/bundled/<name>.vst3 and .clap
cargo run --release --bin step-sequencer-standalone -- --backend dummy --tempo 110
```

Check changes to the editor in a host or the standalone (`--backend dummy` plays without audio or MIDI devices), since the tests only cover the sequencer and the patterns. Check changes to timing or MIDI routing in a real host too: hosts differ in how they report loops and route MIDI out of plugins.

## Where things are

- `src/sequencer.rs`: the timing engine: steps locked to the song position (ADR 0003), sounding notes and their note-offs (ADR 0005), chance (ADR 0007), ties and ratchets (ADR 0008). Its tests are in `src/sequencer/tests.rs`.
- `src/pattern.rs`: lanes, `PatternData`, the atomic `PatternBank` and its saved format (ADR 0004), and the Randomize, Clear and Shift tools.
- `src/lib.rs`: parameters, MIDI in (transpose and thru, ADR 0009), MIDI out, the plugin type (ADR 0006) and what the editor reads. `src/editor.rs`: the window.
- `src/scale.rs`: scales and quantizing. `src/notes.rs`: note names.
- `installer/`: the Windows wizard (`windows/`, ADR 0012), the macOS package (`macos/`, ADR 0014) and the Linux packages (`linux/build.sh`: .deb, .rpm and Arch, system-wide, ADR 0015).

## Rules the code depends on

- **Real-time safe `process`:** the sequencer's buffers are fixed-size arrays and the thru buffer is allocated in `Default`; never allocate or lock on the audio thread. `assert_process_allocs` fails debug builds that allocate in `process`, and `processing_never_allocates` makes the same check in the tests; keep it passing.
- **No hanging notes** (ADR 0005): every note-on must go through `Sequencer::play`, which records it until its note-off. Any new way for playback to stop or move (a new parameter, a new transport case) must release the sounding notes. `assert_no_hanging_notes` in the tests checks the balance; use it in new tests.
- **Timing comes from the song position** (ADR 0003): don't add a sample counter that runs on its own. The exact-sample test covers several sample rates, tempos, rates and block sizes; keep it passing.
- **Chance is deterministic** (ADR 0007): randomness on the audio thread comes from `hash(seed, step, purpose)`, never from a generator that advances or from the clock.
- **Saved identities are permanent:** hosts save the parameter `#[id]`s, the enum variant `#[id]`s, the `#[persist = "patterns"]` key and its format (add fields, don't rename them), `CLAP_ID`, `VST3_CLASS_ID`, the AU's type, manufacturer and subtype codes in `au/CMakeLists.txt` (ADR 0013), the installer's `AppId` (ADR 0012), the macOS package identifiers (ADR 0014) and the Linux package names (ADR 0015). Renaming one breaks every saved session or install, so add new ones beside the old ones.
- **GPL-3.0-or-later:** the project's licence (ADR 0002). A new dependency needs a GPL-compatible licence.

## Pull requests

- `main` only accepts pull requests, and a ruleset requires the checks `Build windows`, `Build linux` and `Build macos-universal` by name. Renaming the build job in `.github/workflows/build.yml` means updating the ruleset. Auto-merge is on, so a pull request can be set to merge once those checks pass.
- A merged pull request publishes a release only when it has a `release:patch`, `release:minor` or `release:major` label (ADR 0011). Leave the label to the user unless they name one.
- Commit with the GitHub noreply address. The repository is public, so personal email addresses, local paths and credentials stay out of commits.
- Stage files by exact path.
- Show visible changes with screenshots in the pull request description. For changes with nothing visible, say so instead.
- After a release, `/update-website` brings `site/` up to date with it.

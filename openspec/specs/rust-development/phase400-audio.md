# Phase 400 — Exchange audio lifecycle on Apple silicon

[Protocol](evidence.md#phase-215-desktop-measurement-protocol) and [test](../../../apps/blue/src/workbench/offline/tests/authoring/exchange/lifecycle.rs). Rust 1.101.0 GPUI debug test client on `d9f773064` plus the Phase 400 probes, Mac15,6, macOS 27.0.1 (26A434), Csound 7.1.0. The Apple silicon app from `ee570a411` supplied these two binaries. SHA-256 values follow.

| Input                                                                              | Digest                                                             |
| ---------------------------------------------------------------------------------- | ------------------------------------------------------------------ |
| blue-engine                                                                        | `450486b1ff5e7de66efa2f0844b987d9bb4eeb2d028f15a43b15c6806ec65cd7` |
| libzmq.5.dylib                                                                     | `8d2d188fddf81a9d865a546f2851772151c7b80f5aef4f8bad7b936e20c8410a` |
| [Exchange study](../../../rust/fixtures/exchange-study.blue) before receiver edits | `3714d0da65fa3d98469181c953836308c18520992209e9323ba305eca49f3b73` |

Use fresh private directories for HOME, TMPDIR, XDG config, cache, data, BLUE_VERIFY_USER_DATA_PATH and BLUE_LIBRARY_LEGACY. Set CSOUNDRC and CSOUND7RC empty. Point BLUE_ENGINE_PATH and BLUE_ZMQ_LIBRARY at the above files under Contents/MacOS and BLUE_HOST_BINARY at the local debug blue-host. Build from the root with `node rust/toolchain.mjs gpui test --locked --bin Blue --no-run`. From apps/blue run the resulting test executable with `--ignored --nocapture --test-threads=1 desktop_exchange_cancel_at_progress desktop_exchange_stop_and_replay`. Use only the test client and its null backend. Three warmups then 20 measured pairs per series, serial execution, monotonic microseconds relative to each test's origin. OS caching, power, disk pressure and concurrent development builds uncontrolled. Measurements include GPUI headless dispatch, simulated picker replies and polling. All results are descriptive.

## Play and replay

All [46 passes](phase400-signal.csv) succeeded with paced null output at 48 kHz and 64 frames per block. The first complete live stereo frame with finite left sample magnitude above 50/32768 was always 12,033. This agrees with the closed file's onset after 0.25 seconds of authored silence. The test additionally checks both channels for finite samples and verifies first-note symmetry, frequency and peak, sufficient captured frames, saved XML and clean history.

Milliseconds from simulated Play or replay, except the last row timed from Stop. Median and nearest-rank p95, followed by the measured range.

| Boundary                          | Play                                | Replay                              |
| --------------------------------- | ----------------------------------- | ----------------------------------- |
| Session admitted                  | 138.202 / 190.544 (121.900–221.154) | 131.874 / 170.915 (119.832–174.951) |
| First live signal observed        | 392.851 / 451.065 (368.605–476.328) | 383.856 / 428.268 (370.880–586.510) |
| Stop to generation lock available | 102.151 / 122.378 (28.546–126.857)  | 117.338 / 135.763 (74.394–253.711)  |

Admission is the first successful return to the desktop worker after [host compilation acknowledgement](../../../rust/crates/blue-host/src/engine/session.rs) and session setup. It bounds compilation from above. Signal timing includes master-file buffering and desktop polling with 10 ms sleeps. Neither timestamp locates the engine's precise internal completion time. Stop measures availability for another Play. Process exit, physical latency and native presentation remain unverified.

## Render and retry

On the original 64-frame [pilot](phase400-pilot.txt), five pairs including three warmups completed. The sixth observed the 5% report followed by 4,001,333 audio microseconds before the simulated click. The test rejected this missed cancellation window. It stopped the series before checking the sixth destination or retry. No pilot observations enter the following distribution.

For the separate progress trial only, replace the sole `<diskKsmps>64</diskKsmps>` with `<diskKsmps>1</diskKsmps>` before loading. SHA-256 before receiver edits is `5fcd845f2327e0d8362a2867d3f2cba64f7878882b256dc752911a65c60b3f8e`. This increases control work while preserving all four authored seconds. It leaves the desktop render path, cancellation button and PCM checks intact. The original late pre-publication study uses different work and a different boundary.

The [initial one-frame series](phase400-click-only.csv) measured click-helper entry. Review identified that the event loop can process more reports before dispatch. These observations are excluded from the request measurements below. Both that series and the pilot checked progress only through click-helper entry.

All [23 corrected progress pairs](phase400-progress.csv) passed. The first qualifying raw report in each was 200,000 audio microseconds (5%). A test-only timestamp inside `Job::cancel` immediately after the cancellation request distinguishes that request from click-helper entry and return. After worker release, compare the maximum progress received through each boundary. Reject a reported end through the request. Among measured pairs, progress at click-helper entry was 5–42% (median 7.5%). At the request it was 5–63% (median 7.5%). Pair 4 advanced from 27% to 63% during dispatch. Reports can arrive together and the actual frame when synthesis ceases is unknown.

| Boundary                                  |  Median | Nearest-rank p95 |           Range |
| ----------------------------------------- | ------: | ---------------: | --------------: |
| Trigger to click-helper entry (ms)        |   0.124 |            0.268 |     0.096–0.307 |
| Click-helper entry to request (ms)        |   3.421 |            4.494 |     3.097–7.284 |
| Request to observed worker release (ms)   |  41.791 |           43.717 |   39.774–43.833 |
| Retry to observed WAV publication (ms)    | 143.322 |          148.029 | 119.136–148.209 |
| Verified audio seconds per elapsed second |  27.909 |           30.238 |   26.989–33.575 |

The picker substitutes a fresh path. A competing file appears after the trigger because the desktop refuses pre-existing files before rendering. Each Cancel had to return the cancellation diagnostic, preserve the file bytes and leave no staging after worker release. Retry reused that path after removal of the sentinel. Each WAV contained 192,001 stereo PCM16 frames at 48 kHz. Validation checks pitch, onset, duration, gain, channel polarity and silence. Every pair also verified clean history at its saved position, unchanged project bytes and empty output directory after test cleanup.

The raw pilot text uses the initial click-only CSV column order up to speed, with the final two columns logged separately on the threshold line after its trigger timestamp. The pilot ended with an assertion failure, retained separately from the successful variant. The new run leaves the original 64-frame matched comparison, larger projects, installed desktop measurements, other platforms and physical output open. Existing late cancellation and exchanged composition regression tests passed separately. No native UI, host protocol, dependency, asset or licensing changes.

## Context

Phase 209b at 9478e224f. The existing Sync and Re-Pitch PCM fixture puts three readers on one Track. Multiple Tracks and tempo ramps have separate coverage. Score stretch still requires constant seconds per beat over a pass.

## Decisions

Build on rust/crates/blue-host/tests/prepared_track_media.rs. Split the current three-placement fixture over two keyed audio Tracks with different onset times. Test shared Sync derivatives, a separate Re-Pitch derivative and independently identifiable channels. Keep the dry Mixer qualification in csd/playback/runtime/track_media.rs and limits in score/scheduled_track.rs. Check the combined result against separate renders, using identical engine, rate, block size and render bounds. Record sample alignment, duration, peak and RMS deviation with justified thresholds before interpreting results.

Compare packages/blue-app/src/main/clip-stretch-preparation.ts and rust/parity/scheduled-media-audio.mjs. The latter proves Original-speed ramps only. Keep that positive control. Test a step from 60 to 60.01 and a linear ramp inside a stretched span against score/render/stretch.rs::score_fields. Check constant segments and exact boundaries separately from whole-profile qualification. Record the Electron outcome, including unsupported cases. Do not infer a reference waveform for an unsupported input.

Correct demonstrated reader identity, ordering or retirement failures in the existing host only. Verify immutable source identity at publication. Exercise cancellation before preparation completes, same-size replacement, cleanup after the last reader and a fresh replay. Keep tests with real engine and timing opt-in. Deterministic eligibility and stale-result checks remain ordinary tests.

## Scope and rollback

Variable-tempo Sync and Re-Pitch need a separate offline timing contract and PCM oracle before enabling either mode across ramps. If qualification fails, retain the previous eligibility checks and behavior. No migration or change to authored XML is required.

## UI scope

No visible change. This qualifies existing scheduled readers and refusal paths. No controls, styles or transport states change.

## Constitution and license review

Preserve typed project edits, history and immutable playback inputs. Under Principle IV, keep Project Play on its own qualified Blue Engine server, separate from standalone CSD. Keep grants project-scoped. Use existing host adapters and keep file and engine work off the UI thread. Retain platform diagnostics wherever the managed backend is unavailable. No new OS integration.

Original GPL-3.0-or-later work within Blue under LICENSING.md. Use Electron and live TypeScript as behavioral references. Preserve MIT and Apache-2.0 notices. No copied assets or source, new runtime, build or packaging dependencies, Node launch, helper expansion or bundled files.

## Context

Phase 209c follows the two-Track comparison in Phase 209b. At 48 kHz with a 64-frame block, a 19,200-frame stereo excerpt stretched to 38,400 frames lost an isolated first-frame impulse in Rust. Electron preserved it but also replayed it near the end. The post-170 waveform alignment change c1cb93e80 concerned visual sampling.

## Decisions

Compare Electron's packages/blue-data/src/score/audio/audio-clip-stretch.ts with rust/crates/blue-data/src/project/score/render/stretch.rs. Electron warms analysis by wrapping the selected recording, blends native-pitch edges and attenuates the final millisecond before a silent block. Rust retains independent silence-padded channel tables and a full authored tail. Do not move the entire clip, compensate with gain or assert spectral sample equality.

Use pass-relative time including partial entry. Read the selected recording at native pitch with bounded linear interpolation in each existing channel table. Use the dry attack for the first quarter of a window bounded by 12 ms, one quarter of the selected recording and one quarter of the pass. Smoothly blend into the continuously running stretched signal during the rest of that window. Apply existing fades afterwards. Keep the same reader in the offline derivative worker. No new tables or scratch ownership.

## Scope and rollback

Test exact impulses, independent stereo timing, mismatched rates, short windows, partial starts, authored fades, opposite-edge silence and Re-Pitch tail. Compare unshifted Rust prepared and disk PCM and separately record intentional Electron differences. Keep permissions, engine and fixed-tempo limits. Revert the attack blend if qualification fails. No migration.

## UI scope

No visible change. This adjusts synthesized audio without changing controls, gestures or focus.

## Constitution and license review

Continue producing host-neutral CSD from immutable project data. Under Principle IV retain the qualified engine and current host work boundaries. Use only disposable fixture audio and opt-in silent engine tests. No new file authority or platform API.

Original GPL-3.0-or-later implementation under LICENSING.md within Blue. Use Electron as a behavioral reference. No copied assets, dependencies, runtime, Node launch, helper expansion or packaging change. Preserve existing notices.

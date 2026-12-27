## Context

At d7d3d693a, Electron's `packages/blue-data/src/blue-data/csd-audio-clip-score.ts` tests the audible interval against a constant tempo. The edge cases in `packages/blue-data/src/blue-data/csd-policy.test.ts` include steps at both ends. Rust's `project/score/render/stretch.rs` checks the whole pass. Phase 209b measured fixed-clock scheduling and compared ordinary compiler decisions. This study uses an unclipped pass so the two intervals coincide.

## Goals / Non-Goals

Verify audible timing, isolation and pitch with varying tempo outside the pass. Exercise refusals inside it. Preserve the prepared scheduler's existing clock limit. Do not qualify time-varying stretch, seeks, new authority, hardware output or additional playback profiles.

## Decisions

- Share one synthetic project across ordinary Rust tests and the existing opt-in disk comparison. A half-second stereo excerpt at 120 source BPM lasts one beat in a 60 BPM interval. It starts at beat 2 and ends at the exclusive boundary at beat 3.
- A 120 BPM step into 60 BPM gives one second of lead-in. A linear ramp in seconds per beat gives two beats times the average of 0.5 and 1 seconds, or 1.5 seconds. Measure the one-second pass and silence on both sides. Check both channels in the central half-second for 440 and 660 Hz with Sync or half of each frequency with Re-Pitch. The source uses 880 and 1100 Hz before the selected region and 1320 and 1540 Hz after it. Require each channel to exceed 1000 PCM16 RMS in every 50 ms window from 50 to 950 ms.
- Compare each renderer independently with those values. Sync attacks and interpolation differ. Keep the existing byte comparison for overlapping Original clips. Use the existing offline engine harness, temporary directory and timeout. Move each boundary inward by 0.01 beat and by 1/48000 beat (one sample at 60 BPM) and check the tempo-specific failure before rendering.
- Require Rust ordinary realtime and disk generation to agree on admission. Compare TypeScript only on disk. Rust allows a four-ULP rounding tolerance at the exclusive end, while TypeScript compares strictly. The one-frame change exceeds this tolerance. Assert that prepared playback rejects the multi-tempo project before any media request. Keep existing fixed-clock paced-null comparisons as separate controls.

## Risks / Trade-offs

Allow one 64-frame control period outside the passage and a 1024-frame analysis window inside for the measured signal edges. Half-second zero-crossing counts resolve two Hz. Allow two counts of deviation. Require the Rust Re-Pitch lanes to retain the last nonzero frame and match the last selected source sample within one PCM16 step. The TypeScript reader applies closing silence as documented in Phase 209c. Log results by channel and renderer so a discrepancy remains attributable. The comparison runs only with an explicit engine and host. Report platforms exercised separately.

## Migration Plan

No migration or production changes. Removing the fixture and its tests restores the prior verification scope.

## UI scope

No visible change. The comparison compiles synthetic projects and inspects offline PCM without opening the desktop.

## Constitution and license review

Original GPL-3.0-or-later tests adapt Blue's existing `rust/fixtures/scheduled-track-excerpt.blue` in the same scope. The source audio is generated in the test. Electron supplies a behavioral reference through the existing comparison harness. No external code or assets, new runtime, build or packaging dependencies, desktop Node use, service bindings, permission changes or notice updates. The portable model remains host-neutral.

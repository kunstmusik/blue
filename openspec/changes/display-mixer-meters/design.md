# Phase 65 — Mixer meter display

## Context

Phase 63 supplies the signal map. Phase 64 supplies observations bound to one project performance. Mixer XML already stores enablement and five supported profiles. The Mixer panel currently has no measured display.

## Goals / Non-Goals

Present real readings, clear actions and persisted preferences in the existing Mixer. Keep readings, timers, subscription state and held peaks out of project data. Defer live writes and separate meter-only popout features.

## Electron UI reference

Inspected the Electron build from `de8c8f666` against `a4abb4b42` with an isolated profile. Used a disposable copy of `rust/crates/blue-data/tests/mixer-insert-study.blue` on macOS, 2×, Blue dark theme, maximized Mixer at 1200×768 and 100% zoom. The second screenshot shows the 900×650 mixer at 120% zoom. Playback was stopped.

Follow `packages/blue-app/src/renderer/components/workbench/panels/mixer/MeterCanvas.tsx`, `MeterScaleRuler.tsx`, `meter-layout.ts`, `meter-profiles.ts`, `MixerSettingsDialog.tsx` and `ChannelStrip.tsx`. Enable Meters appears above Panning. Active strips share the 88 px width between the fader, ruler and meter lanes. Idle peaks show -inf, the zero tick is emphasized and both taps remain identifiable. The narrow 120% reference shows level/Post collisions. Keep the same order and add minimum travel and scrolling so every label and route remains usable. The study omits enableMeters. Enable it explicitly on a copy and replay for signal verification. There was no live signal in the planning captures. Obtain a matched real-signal comparison before claiming active parity.

## Decisions

1. Add typed settings commands for the five keys accepted in `project/mixer.rs` and the existing enable flag. Retain disabled profile and validate at the public boundary. Switching profiles remaps the scale, with no generated level changes. Use normal history and playback invalidation for project edits. Take up metering on the next explicit run and never auto-start playback.

2. Use `packages/blue-app/src/renderer/stores/meter-store.ts` and specs 104–105 as the calibration baseline. Use the normalized Phase 64 values. K-profile scale references never change the dBFS numeric peak or overload threshold. Keep a separate state per run, strip and output. Match the reference amplitude floor, 20 log10 conversion, 20 dB/s fall, one-second peak hold, two-second clip latch at 0 dBFS and independent numeric high-water value across outputs. Verify normalization with known full-scale signals. Never infer a value from a fader, a progress line or window refresh.

3. Drive bars, rulers, peaks and pointer geometry from the same profile and rem-scaled bounds. Include both Peak/RMS scales and K20, K14 and K12. Keep clear-by-click, clear by numeric readout, context clear, profile choice and disable actions separate. Clearing a strip resets transient peak and clip state only. Discard pending maxima through the last cleared sequence for that strip so an old frame cannot latch the indicator again. Test with a deterministic clock.

4. Subscribe only while relevant, coalesce repaint notifications and reuse the active Player snapshot when the panel moves. Retire observers and timers on close, dock, stop, failure, changed project or replaced run. A late frame cannot populate a new owner. Count redraws and history activity in ordinary tests. Reserve timing claims for controlled performance runs.

## Risks / Trade-offs

Verify that updates do not rerender the whole project. Test meter-disabled, no compatible engine, silent, clipped, unequal stereo and multichannel cases. Check the narrowest dock and app zoom extremes alongside the matched captures. If engine evidence is unavailable, keep the real-signal acceptance item open.

## Constitution and license review

Checked the ownership, parity, lifecycle and provenance rules before research and after design. Original GPL-3.0-or-later work in the existing Rust and GPUI scopes. Use the in-tree MIT TypeScript data package and GPL-3.0-or-later Electron renderer as behavioral references. Preserve existing licensing and notices. No new dependency, copied asset, XML migration or distribution change is planned.

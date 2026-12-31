## Context

Phase 256e, baseline e93c00773. Electron's packages/blue-app/src/renderer/stores/meter-store.ts rejects nonadvancing sequences and its renderer/browser/mixer-metering.browser.test.tsx exercises reused slots. Rust's blue-host shared subscriber in rust/crates/blue-host/src/engine/unix/meters.rs retains the last good sequence across a defect. A single observation can report a defect and a later valid reading. Desktop MeterPass::invalidate resets both samples and sequence, so directly delivering a delayed window after a bad one can repopulate the display. This is a defensive boundary case. No upstream delivery of that sequence has been observed.

## Goals / Non-Goals

Qualify the existing shared Scheduled Score writer. Keep the host subscriber, ordinary playback, authored project, engine and display layout unchanged. Do not infer results for other writers or physical devices.

## Decisions

Each MeterPass retains its last accepted sequence under the existing sample lock. Invalidation empties all lanes and peaks. Every valid layout has at least one lane, so an empty vector means unavailable. Only a fresh pass starts at zero. A rejected sample cannot advance the sequence. Keep accepting a newer sample in the same observation as a defect. Resetting the whole state loses ordering. A second sequence in the UI would duplicate pass ownership.

Carry the last sequence at invalidation in every subsequent frame of the same pass. If a display last consumed a sequence at or before that boundary, retire its old lane state and numeric maximum before ingesting new readings. Keep the binding and explicit per-strip clear boundaries. A one-shot flag would lose the reset if the UI skipped an observation. Advancing the display cursor beyond that boundary preserves fresh holds.

Use separate tests. Inject reordered and malformed windows at publication without starting audio. In the opt-in capture use the existing scheduled-parameter-mixer held C4 through Play, Stop and replay with a new capture file. Reject the retired pass's peak clear. At settled points before, during and after a 12 dB attenuation compare both Master peaks and RMS to stereo PCM, both source peak ratios to the expected gain and C4 to the captured baseline. Replay the typed inverse. Check continuity in short blocks spanning both transitions before E4. Keep the existing two-percent tolerance for window phase differences. Require the shared writer, no fallback and idle retirement.

## Risks / Trade-offs

The engine and observer use different windows. Compare stationary regions away from the other note and gain ramps. Paced null output needs the matching engine, ZeroMQ and Csound on a supported host. A stalled test machine can miss a checkpoint. Keep the engine check opt-in. Late data on an old pass cannot affect the replacement's independent storage.

## Migration Plan

No migration. The change is local to transient desktop readings and can be reverted independently. No new native service on macOS, Linux or Windows. Record tested platforms separately.

## UI scope

No visible change. Existing Mixer controls, unavailable state, labels, layout and drawing stay intact. Only the acceptance of delayed telemetry after a defect changes.

## Constitution and license review

Original Rust changes in the existing GPL-3.0-or-later desktop scope use the existing Blue test fixture. Electron is a behavior reference. No copied third-party code, new runtime, build or packaging dependency, Node requirement, new asset, script execution, platform integration, grant or notice change. Recheck the integrated diff.

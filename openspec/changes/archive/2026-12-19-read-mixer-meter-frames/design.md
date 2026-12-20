# Phase 64 — Run-scoped engine meter readback

## Context

The desktop uses `blue-engine --run-csound` with BLUE_ENGINE_REPORT_PROGRESS. Its bounded stdout reader accepts elapsed microseconds and stderr captures diagnostics. Electron subscribes to engine.meters in the separate server mode. The one-shot child does not publish that stream.

## Goals / Non-Goals

Measure Phase 63 channels for the same explicit project run, including loop passes. Keep the one-shot process owner, unmetered compatibility and all existing engine clients. No second render, hot control writes, general server migration or visible widgets.

## UI scope

No visible change. Prove host acquisition, isolation and teardown in the Player and native engine before exposing Phase 65 display controls.

## Decisions

1. Request metering only on explicit project playback with both mixer and persisted meter preference enabled. Keep absence in legacy XML off and respect explicit values. Electron can request taps based on engine capability while hidden. GPUI avoids idle overhead and takes up changes on explicit replay. Extend the one-shot path with an optional, versioned meter request using the exact compile map for that pass. Use a bounded manifest supplied by the host and a dedicated per-pass data channel, leaving arbitrary Csound stdout, BLUE_PROGRESS and stderr untouched. Prefer an inherited pipe or equivalent private platform handle over a new engine session. Document version negotiation, limits, framing, sequence, key mapping, per-output units, handle ownership and unsupported behavior in `native/blue-engine/README.md` before implementation. Align semantics with `packages/blue-engine-client/src/meter-codec.ts` and `native/blue-engine/src/ipc/ZmqHandler.cpp`. Preserve the existing server protocol.

2. Use `native/blue-engine/src/main.cpp` and `src/csound/CsoundRuntimeServices.cpp` as the native integration boundary. Check `native/blue-engine/src/engine/CsoundEngine.cpp` for reusable layout resolution and snapshot handling in rebuildMeterLayout and captureMeterValuesIfDue. Extract shared invariants where safe without creating a second engine. Resolve validated channels once and leave missing values unavailable. Normalize raw amplitudes exactly once using the engine’s effective positive full-scale value. Resolve `csoundGet0dBFS` optionally as in `src/benchmark_main.cpp`. This corrects the unit-scale assumption in the current Electron path for non-unit projects. Missing or invalid full scale disables measurements only. Sample completed blocks at a bounded cadence using preallocated storage. No waiting, formatting, I/O, allocation or unbounded work in audio callbacks. Use bounded handoff, tolerate full pipes and reader exit, and keep control reads safe for the Csound thread that owns the instance. A sender cannot delay progress or shutdown.

3. The owner in `apps/blue-gpui/src/engine.rs` binds project, generation, player run, pass and the immutable compile map. Validate counts, lengths, sequence, finite nonnegative readings and membership before publishing a complete frame. Reject broken and oversized payloads before allocation. Preserve channel separation and define the full-scale boundary once. Observe each metering window independently of the 40 ms progress poll. Keep the latest RMS and per-lane maximum observed peaks since consumption, bounded outside project history. Coalescing must preserve a one-window overload followed by silence. Expose sequence boundaries for clear actions.

4. Preserve unmetered playback when a legacy child ignores the optional request. Distinguish unavailable, idle and measured data. A missing capability must neither replay a score twice nor mask a Csound failure. Use `engine/output.rs` cancellation patterns on Unix and Windows. An unfinished optional reader must never fail the progress drain deadline or prevent a successful loop. Close unused endpoints, bound drains and retire samples, workers, temporary resources and readers on stop, failed preparation, loop restart, process exit, replacement and parent shutdown.

## Risks / Trade-offs

Use the same metered standalone realtime CSD with audio directed to a disposable WAV in integration tests. Compare it with the unmetered render, verify measured left and right values for a steady signal and silence, and keep ordinary progress, diagnostics and exit status reliable. Simulate a stalled reader, inherited handles and an older engine. Test cancellation without attaching a device. Cross-platform claims need platform evidence.

## Constitution and license review

Checked the ownership, parity, lifecycle and provenance rules before research and after design. Original GPL-3.0-or-later GPUI and MIT Blue Engine work. Keep file and process ownership explicit. Preserve the native MIT license, existing libzmq MPL-2.0, Boost BSL-1.0 and Csound SDK terms in `native/blue-engine/THIRD_PARTY_NOTICES.md`. Keep the separately provided Csound runtime and existing release inventories. No new dependency, copied asset, XML migration or distribution change is planned.

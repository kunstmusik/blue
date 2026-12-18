# Design

## Context

Java Blue at `3ca3f40579c48a023299a68130d8ab6b9e950974` defines the root score gesture in `TimeBar.java` and rewind in `TransportControls.java`. Electron's `PlaybackControls.tsx`, `toolbar-formatters.ts` and `project-store.ts` at the branch baseline `b66af5504` supply the control order, default displays and marker navigation. Blue already reads and writes the render start, optional end (`-1` means open), loop, markers and score timing. Realtime CSD generation already slices the score.

## Goals / Non-Goals

Audition a selected passage, track its position and repeat it. Preserve desktop file and permission boundaries, editor state, application zoom and keyboard access. Keep the one-shot player. Live seek, pause, sample-contiguous loops, marker creation and alternate clock formats are separate work.

## Decisions

- One document owns authored timing. A transport projection supplies detached revision-bound patches and musical time conversions. The host retains inverses in the same linear history as text, moving its savepoint only after successful save. Reject stale input. Require pending text to be applied or discarded before range edits.
- The root ruler owns the pointer preview and commits once on release. Shift bypasses enabled snap. Aborting a gesture drops its local state. A click clears the end. Moving to a marker keeps a later end. Rewind clears the end. Follow is local view state. Active pattern cells and clip durations extend the ruler. The ruler owns the edge-scroll task until release or cancellation. A legacy equal end remains in XML and is treated as open for timing.
- GPUI requests a bounded stream of elapsed rendered microseconds on standard output from one-shot Blue Engine. Csound diagnostics remain on standard error. The initial clock anchors at the committed start and follows elapsed audio through the project tempo map. The project's numeric Global Score tempo table supplies the clock when the score map is off. Opaque expressions and multiple score sections remain outside this clock. Never infer music time from process startup.
- Player owns the generation token, snapshot, child and monitor. Stop, project commits, history travel, replacement or close cancel the current request. Only successful playback with positive reported progress can repeat the same snapshot. This avoids rerunning Java generation for each pass. Progress-enabled runs also check the Csound error count since end of score can follow an instrument initialization failure. Interruptible readers are cancelled and joined on teardown. Each pass opens a new performance and can leave a gap. An old engine can play once without reporting progress.
- Controls use the existing GPUI asset set, rem sizing and overflow at small widths. Keep Play and Stop reachable at all app zoom levels. Raw sources retain their own commands.

## Risks / Trade-offs

The clock reflects audio processed, subject to device buffering. A slow consumer cannot be allowed to accumulate telemetry. Keep one latest position per performance, bound line parsing and test blocked and missing reports. Do not start speakers as part of automated validation.

## Constitution and license review

The preflight and final design checks retain canonical XML, native and WASM operations, explicit opt-in for execution, typed history and host-owned resource cleanup. This is original implementation within existing Blue scopes. Java and TypeScript are behavioral references only. Preserve the GPUI and Rust distribution obligations in their READMEs and the native MIT license and third-party notices. No added dependencies, copied source or new bundled assets.

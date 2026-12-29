## Context

Electron at e9dc63e0e in packages/blue-app/src/main/project-audio-coordinator.ts records desired lifetime separately from manual Power. Historical spec 129 US4 replaces a completed whole-Score performer. GPUI only installs a preference hold on compatible cold starts.

## Goals / Non-Goals

Preserve healthy managed input on Stop and avoid restarting performers as a side effect of changing settings. Never implicitly authorize project scripts, media or devices. Do not alter the project, undo or scheduled writers.

## Decisions

Each shared run owns a single optional atomic hold. An existing managed run with confirmed active or paused transport may acquire it once. Preference changes update the same flag across UI and worker snapshots. A released hold still owns the run until the existing idle checks pass. Explicit Power never adopts the flag. Keep preparation, unconfirmed sessions, ordinary fallback and audio bins outside promotion. Retirement discards the run and its flag.

The existing stock Score performer is single-use. In rust/crates/blue-host/src/engine.rs, play_stock starts a parked revision once and stop consumes the session. In rust/crates/blue-host/src/engine/unix/stock.rs, Completed rejects another Play and stop_stock removes the stock owner. Pause preserves the current playhead and cannot implement a new Play from the beginning.

Preparing another stock performer could repeat authored Global Orchestra initialization at Stop. It would also be wasted if replay compiled the project again. Keep independent stock playback on the existing lifecycle and exercise Stop, explicit replay and natural completion with Always On selected. No warming at project open, edit, Stop or completion. Scheduled Score editing, host-assisted generation, audio bins, Track media and independent ordinary fallback retain their existing ownership.

## Follow-up

Qualify a reusable parked output independent of Csound project initialization, or a checked engine transition that safely resets the consumed stock performer. Require no duplicate initialization, fresh revision and permission checks, consumption by the next Play, explicit release and safe cancellation before extending this profile.

## Risks / Trade-offs

A stale UI snapshot must not transfer a hold to a replacement worker. Stop immediately after mode selection must use the confirmed run even before the next observation. Silent engine tests complement deterministic queue tests. Hardware and untested platforms remain open.

## UI scope

No visible change. Existing transport controls report ownership and readiness.

## Constitution and license review

Original GPL-3.0-or-later GPUI changes only. No dependency, Node.js, asset, build, packaging, notice or permission changes. Use the same managed engine and GPUI cross-platform services on macOS, Linux and Windows.

# Design

## Context

At fc675c7b4 Electron's `packages/blue-data/src/mixer/live-mixer-plan.ts` enumerates both taps of each channel. Its indexed site loop in `blue-data/csd-mixer-codegen.ts` separates execution order from processor lifetime. Rust already preserves a startup control across strip changes but restricts installed numeric controls to source Pre and Master Post.

## Goals / Non-Goals

Support both taps for the existing one- and two-control manual bank on qualified ordinary stereo Score passes. Preserve selector, automation, mono, shared playback and private definition restrictions. No new gestures, runtime permissions or automatic playback.

## Decisions

Keep one ordered placement path. The model authenticates bindings and records each strip key, tap and preceding Send count. The host checks old and new physical rows and Subchannel owners. A surviving key keeps its processor and numeric ports. The host publishes only after the expected revision is acknowledged. Failure retains the old owner, and Undo uses the same route checks.

### Independent Score warming

Electron's `project-audio-coordinator.ts` fences quiet preparation by document and generation, waits for retirement and can cancel. In Rust `apps/blue/src/engine/server.rs` retires a completed stock pass and `blue-host/src/engine.rs` consumes the session on Stop and joins the worker. Preparing a replacement would repeat project initialization. Retain Phase 333's shared-session behavior. Defer independent warming until a host can keep a silent output device separate from a disposable performer. Require explicit Play and fresh document, generation, device and grant checks before loading any new project program. Release on Audio Off, preference withdrawal at idle, project switch, device loss or closure and reject late preparation. Verify silence, a single initialization per explicit Play and no surviving workers before adoption. This assessment is by source only.

## Risks / Trade-offs

Sparse slots can outlive graph order. Verify dynamic Subchannels with higher slot numbers than Master, reject role mismatches and preserve Master last. Use separate held-note and deterministic checks. Neither establishes hardware timing.

## UI scope

No visible change. Existing Mixer moves and history commands use a wider set of native live placements. The Electron site loop is the reference for ordering.

## Constitution and license review

Original Rust and tests within the existing GPL-3.0-or-later workspace. Electron supplies behavioral reference only. No dependency, asset, license, XML, project history or execution authority change.

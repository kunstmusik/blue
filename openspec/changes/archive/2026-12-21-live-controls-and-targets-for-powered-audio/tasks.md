## Implementation

- [x] 1.1 Compile enabled Track instruments, filter emitted targets, populate live-only manual channels, and add `prepare_live_input_plan`, `orchestra_input_target`, and `track_input_id` in `blue-data` with unit tests.
- [x] 1.2 Add `EngineSession::prepare_input_with_plan` in `blue-host` passing live-only controls and mixer gate catalog into the shared input session.
- [x] 1.3 Upgrade GPUI input routing to `MidiTarget` / `LiveTargets`, add `Port::advance_revision`, wire `LiveReady` and `delivery.flush` through the powered launcher worker, and reconcile live control/gate edits and previews without stopping Project Audio or dropping held notes.
- [x] 1.4 Add opt-in engine regression tests verifying live BSB/mixer/gate edits while holding a note and focused named Orchestra and Track playback on powered live-only audio.

## Delivery

- [x] 2.1 Checks — Run `pnpm spec:ready live-controls-and-targets-for-powered-audio`, `BLUE_ENGINE_PATH=/Users/stevenyi/.codex/worktrees/rust-gpui/blue3/apps/blue-gpui/target/debug/blue-engine pnpm --dir /Users/stevenyi/.codex/worktrees/rust-gpui/blue3 rust:ui:test project_audio_ -- --include-ignored`, `pnpm --dir /Users/stevenyi/.codex/worktrees/rust-gpui/blue3 rust:ui:verify`, `pnpm --dir /Users/stevenyi/.codex/worktrees/rust-gpui/blue3 rust:verify`, `pnpm spec:check`, and `git diff --check`.
- [x] 2.2 Licensing — Confirm original Rust/GPUI code within existing repository licenses with no new dependencies or copied third-party source.
- [x] 2.3 Review — Verify Direct Channel isolation from synthetic Track IDs, non-revoking `Port::advance_revision` for live edits, and automated parameter locking.
- [x] 2.4 Evidence — Record implementation and verification results in `openspec/specs/desktop-workbench/evidence.md`.

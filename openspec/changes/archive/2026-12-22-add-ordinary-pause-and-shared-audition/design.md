# Design: Ordinary playback pause and shared in-engine audition

## Electron UI reference

Baseline source: `packages/blue-app/src/main/shared-audition.ts`, `packages/blue-app/src/main/audition-score-objects.ts`, and `packages/blue-app/src/renderer/stores/playback-store.ts` at `03557fac19e1e1c504ebcb0fd6d054641be0973e`. No live screenshot capture exists yet for ordinary GPUI pause/resume or in-engine audition; visual parity verification is limited to source comparison and headless GPUI tests in this change.

- Electron keeps a running shared engine session alive during ScoreObject audition by staging a candidate audition score and adopting it over `runtime-score-shared-audition-v1`, then stopping or returning to Parked project transport without tearing down the engine.
- Electron pauses/resumes RuntimeScore playback through shared transport controls (`PAUSE`/`RESUME`) while disabling pause when the active pass lacks shared RuntimeScore transport.
- Intended differences:
  - When a selection is ineligible for shared in-engine audition (missing `runtime-score-shared-audition-v1`, live-only `ManagedInput`, `AudioClip`, incompatible rate/ksmps, or missing live orchestra instruments), GPUI falls back cleanly to its existing `audition_yield_fence` + _"Render selection separately?"_ prompt.
  - Non-RuntimeScore `START_QUALIFIED` / CLI fallback passes intentionally keep `runtime_pause_control() == None` rather than simulating pause.

## Constitution and license review

All changes are original Rust implementations within the existing GPL-3.0-or-later repository scope (`rust/crates/blue-host`, `apps/blue-gpui`). No C++ changes, new dependencies, third-party code, or bundled assets are introduced. Protocol layouts match the repository's own `native/blue-engine/src/protocol/RuntimeScoreProtocol.{h,cpp}` and `RuntimeScoreSharedSession.cpp` definitions directly.

## Technical design

### 1. `blue-host` ordinary pause/resume (`Scheduled` and `TrackMedia`)

- `Stock` already implements `EngineSession::pause_stock` and `resume_stock` in `unix/stock.rs`.
- `Scheduled` (`unix/scheduled.rs`): add `paused: bool` to `scheduled::Session`, implement `Peer::pause_scheduled` and `Peer::resume_scheduled` via `Request::SharedControl` (`Control::Pause` / `Control::Resume`), wait for `Applied` proof in `shared_read`, verify `snapshot.transport == Paused` / `Playing`, and allow `stop_scheduled` from both states. Reject `publish_scheduled` cleanly while paused so revision/pause invariants cannot drift.
- `TrackMedia` (`unix/track_media.rs`): track `paused_at: Option<u64>` and `paused_frames: u64` on `track_media::Session`. On `Pause` proof at `(pause_frame, _)`, record `paused_at = Some(pause_frame)`. On `Resume` proof at `(resume_frame, _)`, accumulate `paused_frames += resume_frame.saturating_sub(pause_frame)` and clear `paused_at`. Shift `terminal_frame()` by `paused_frames`, allow advancing wall-clock frames while `Paused` with frozen `beat`/`frame` reporting, and allow `stop_track_media` from both `Playing` and `Paused`.

### 2. `blue-host` `runtime-score-shared-audition-v1` codec and `clips::Session`

- Add `Request::SharedTransactionStage` (`0x65`), `SharedTransactionDecide` (`0x66`), and `SharedTransactionRead` (`0x67`) in `protocol.rs`.
- Record `audition_capable = has("runtime-score-shared-audition-v1")` in `unix.rs` and expose `EngineSession::supports_shared_audition(&self)`.
- Implement v1 binary encoder/decoder in `shared/transaction.rs` matching `RuntimeScoreProtocol.cpp`:
  - `SHARED_TX_VERSION = 1`, 80-byte little-endian `SharedTxHeader`.
  - `stage_audition`: `[1, 0, header(80B), 2, tag=1, len=24u32, start_beat, end_beat, tail_seconds, tag=2, len=u32, score_wire]` requiring `end_beat > start_beat` and matching `score_wire` fields (`owner`, `revision == candidate`, `expected_applied_revision == 0`, `end_beat >= stage.end_beat`, `tail_seconds == stage.tail_seconds`, no clips/fixedChannels/loop/reanchorBeat).
  - `decide`: `[1, action, header(80B), anchor_beat(f64)]` (90B) enforcing `candidate != 0` iff `Adopt | Cancel` and `anchor_beat == 0.0` unless `Return`.
  - `read`: `[1, owner(16B), after_sequence(8B)]` (25B); `Receipt`: 51B; `Snapshot`: `53 + 51 * count` bytes.
- Add `SharedAuditionState` on `clips::Session` and `audition_active: bool` on `ClipSessionState`.
- In `clips_state()`, when `session.audition.is_some()`, poll `SHARED_TRANSACTION_READ` first: while `mode == Audition`, return `ClipSessionState` with `audition_active: true`, `transport: Playing`, `beat`, `frame`, `run_token`, empty tracks, and drained output without tripping normal `track_keys` checks; once `mode != Audition`, clear `session.audition`, sync `clock.run`, reset `score/launcher/paused/bounded = false`, and fall through to normal `shared_read()`.
- `start_shared_audition` stages and adopts the score, cancelling any pending candidate on non-`Applied` outcome. `stop_shared_audition` checks current mode and sends `Decide(Stop)` with `candidate = 0`, handling natural-completion races (`Stale`).

### 3. `apps/blue-gpui` transport pause and shared audition routing

- Add `OrdinaryPauseCommand::{Pause, Resume}`, `OrdinaryPauseState { run, paused, pending }`, and `PauseHandle` on `engine::server::Run`.
- Wire `PauseHandle` into `stock.rs`, `scheduled.rs` (holding live note publication while paused), and `track_media.rs`. Leave raw `START_QUALIFIED` / CLI fallback runs with `pause: None`.
- Add `RuntimePauseOwner::{Launcher, Ordinary}` to `RuntimePauseControl` in `workbench/transport.rs`, checking `clips_status()` first (disabling pause while `audition_active`), then `player.ordinary_pause_status()`. Route `control_runtime_pause`, `transport_pending()`, `play_or_join`, `toggle_csd`, `RenderStopProject`, and `stop_transport` consistently.
- Add `supports_shared_audition` and `audition_active` to `LauncherStatus`, plus `LauncherCommand::{Audition(Box<PreparedScheduledScore>), StopAudition}` in `launcher.rs`. Guard `score_finished` so ending an audition never shuts down powered Project Audio.
- In `workbench/audition.rs`, check in-engine eligibility (`supports_shared_audition`, non-`AudioClip`, valid compiled `PreparedScheduledScore`, matching `sample_rate`/`ksmps`, all target instruments present in startup orchestra). Eligible auditions send `LauncherCommand::Audition` with zero confirmation prompt or engine teardown; `stop_transport` sends `LauncherCommand::StopAudition` while `audition_active`. Ineligible auditions fall back to the existing yield-and-render-separately dialog.

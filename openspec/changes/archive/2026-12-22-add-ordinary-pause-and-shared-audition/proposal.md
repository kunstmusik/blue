## Why

Ordinary RuntimeScore playback (Stock, Scheduled, and TrackMedia) currently offers no Pause or Resume control in `blue-gpui` even though Blue Engine's shared RuntimeScore protocol already supports `Control::Pause` and `Control::Resume` (`pause_stock`/`resume_stock` already exist in `blue-host`). Separately, auditioning selected ScoreObjects while Project Audio is running forces a confirmation dialog and tears down the live engine session, even though Blue Engine already implements `runtime-score-shared-audition-v1` (`SHARED_TRANSACTION_STAGE`, `DECIDE`, and `READ`) for zero-teardown in-engine audition.

## What Changes

- Expose `pause_scheduled`, `resume_scheduled`, `pause_track_media`, and `resume_track_media` on `blue_host::engine::EngineSession`, matching existing `pause_stock`/`resume_stock` semantics and tracking paused frame shifts on `TrackMedia`.
- Add `Request::SharedTransactionStage` (`0x65`), `SharedTransactionDecide` (`0x66`), and `SharedTransactionRead` (`0x67`) plus the v1 binary codec in `blue-host`.
- Track `runtime-score-shared-audition-v1` capability on `blue-host` peers and expose `supports_shared_audition`, `start_shared_audition`, and `stop_shared_audition` on `EngineSession` without breaking `clips_state()` invariants while an audition owns transport.
- Add `PauseHandle` on `engine::server::Run` wired into Stock, Scheduled, and TrackMedia workers, keeping non-RuntimeScore `START_QUALIFIED` / CLI passes unpausable (no fake pause).
- Generalize `RuntimePauseControl` with `RuntimePauseOwner::{Launcher, Ordinary}` so toolbar Play/Pause/Resume, `Cmd/Ctrl+R`, `F9`, and `Stop` work uniformly across Launcher and ordinary RuntimeScore playback.
- Add `LauncherCommand::{Audition, StopAudition}` and in-engine audition eligibility checks in `apps/blue-gpui/src/workbench/audition.rs`, falling back seamlessly to the existing yield-and-render-separately prompt when the active session cannot host the audition in-engine.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `host-execution`: Adds ordinary RuntimeScore pause/resume (`Scheduled` and `TrackMedia`), `runtime-score-shared-audition-v1` capability reporting, and shared audition transaction execution on `clips::Session`.
- `desktop-workbench`: Adds ordinary RuntimeScore pause/resume controls in the workbench transport and zero-teardown shared in-engine ScoreObject audition with automatic fallback to separate rendering.

## Impact

- `rust/crates/blue-host/src/engine.rs`
- `rust/crates/blue-host/src/engine/protocol.rs`
- `rust/crates/blue-host/src/engine/shared.rs` & `shared/transaction.rs` (or `shared/wire.rs`)
- `rust/crates/blue-host/src/engine/unix.rs`
- `rust/crates/blue-host/src/engine/unix/scheduled.rs`
- `rust/crates/blue-host/src/engine/unix/track_media.rs`
- `rust/crates/blue-host/src/engine/unix/clips.rs`
- `apps/blue-gpui/src/engine/server.rs`, `stock.rs`, `scheduled.rs`, `track_media.rs`, `launcher.rs`
- `apps/blue-gpui/src/workbench.rs`, `workbench/transport.rs`, `workbench/audition.rs`

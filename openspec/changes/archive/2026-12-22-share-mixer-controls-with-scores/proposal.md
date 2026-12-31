## Why

An eligible Score with an enabled mixer currently gets neither shared playback nor live mixer edits: a shared candidate is prepared, its gates force the ordinary writer, and the live mixer startup is skipped because a candidate exists. Electron plays such Scores on its shared session. The review of Change 2 also left two gaps: a meter frame still in transit at a transition can be reported, and refused Send recovery is verified only against simulated replies.

## What Changes

- Let shared Scheduled and Track audio Scores own mute and solo gates, levels, pan and manual instrument controls through the existing ordered delivery.
- Keep note moves working after a control edit in the same pass.
- Read mixer meters from the shared session for those Scores.
- Discard meter frames until a full publication interval has passed after a transition.
- Let the first routed Send drag after Play preview. The pass started without its routed Send state, so previews worked only after another mixer commit.
- Verify refused Send recovery with real Blue Engine refusals and measured audio.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `desktop-workbench`: Live control of shared Scores and the source of their meters.
- `host-execution`: Control catalogs on shared Scores, the meter discard interval and real-engine Send recovery.
- `csd-generation`: Note moves that ignore values owned by the live writer.

## Impact

- `rust/crates/blue-data/src/project/csd/playback/runtime/{scheduled,track_media}.rs`, `project/engine_plan.rs` and `engine_plan/live.rs`
- `rust/crates/blue-host/src/engine.rs`, `engine/unix.rs`, `engine/unix/{meters,clips,scheduled,stock,track_media}.rs` and track media preparation
- `apps/blue-gpui/src/engine/{live,server}.rs`, `engine/server/{scheduled,track_media}.rs` and `project/playback.rs`
- No wire format, C++ or dependency change
- Stock and Clips generation still refuse an enabled mixer. Live effect inserts and routing revisions on shared sessions, multi-instrument Scores and project automation on shared Scores stay separate changes.

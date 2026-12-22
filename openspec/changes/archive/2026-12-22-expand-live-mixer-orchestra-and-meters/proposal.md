## Why

Blue Engine already publishes mixer meter frames on the ZeroMQ PUB topic `engine.meters` during every `RUNNING` performance, yet `blue-gpui` disables each shared session (Stock, Scheduled, TrackMedia, Clips and powered Project Audio) whenever meters are requested, so enabling meters silently downgrades playback to the ordinary writer. `blue-host` subscribes only to `engine.state`, and shared runtime-score generation never emits `bm_meter_*` taps. The live mixer and live Orchestra are also narrower than the native protocol: `MIXER_ROUTING_CONTROL` (`0x4c`) is unmapped, routed Send amounts cannot be previewed, and the live Orchestra refuses every mixer-enabled or multi-instrument project.

## What Changes

- Thread an explicit metering request through shared runtime-score generation (Stock, shared and qualified Scheduled, live-only, TrackMedia and Clips) so `bm_meter_rms_*` and `bm_meter_peak_*` channels and the meter binding map are produced on request, exactly as ordinary realtime generation does.
- Add the `engine.meters` subscription, a bounded frame parser and key-mapped readings to `blue-host` shared sessions. Frames are advisory: a malformed, truncated, out-of-order, incomplete or non-finite frame retires readings without failing playback.
- Carry shared readings through the existing `MeterPass` and `MeterObservation` path in `blue-gpui`: shared-score preparation, `select_shared` and `start_score_with_clips` no longer refuse metering, shared workers and the launcher publish readings, and Stop, Park, completion and teardown retire the pass.
- Map `MIXER_ROUTING_CONTROL` (`0x4c`) in `blue-host` and use it for manual Send amount previews on routed sessions while gates and Send toggles stay routing-revision barriers.
- Record the verified native contracts and the remaining Rust-side blockers for arbitrary or parameterized live inserts, Pre/Post chains on every strip, pre-fader Sends, live pan, and multi-instrument or mixer-enabled live Orchestra, instead of inventing unsupported payloads or editing C++.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `host-execution`: Adds the advisory `engine.meters` subscription, frame validation and key-mapped readings on shared sessions, plus `MIXER_ROUTING_CONTROL` writes.
- `desktop-workbench`: Adds run-scoped mixer meters to shared Stock, Scheduled, TrackMedia, Clips and powered Project Audio playback with retirement on Stop, Park, completion and teardown, and live Send amount previews on routed sessions.
- `csd-generation`: Adds optional meter taps and binding maps to shared runtime-score generation.

## Impact

- `rust/crates/blue-data/src/project/csd/playback/runtime.rs`, `runtime/track_media.rs`, `runtime/launcher.rs`
- `rust/crates/blue-data/src/project/engine_plan/live.rs`
- `rust/crates/blue-host/src/engine.rs`, `engine/protocol.rs`, `engine/zmq.rs`, `engine/unix.rs`
- `rust/crates/blue-host/src/engine/unix/{scheduled,track_media,clips,stock}.rs`, `unix/mixer/{wire,routing}.rs`, new `unix/meters.rs`
- `apps/blue-gpui/src/engine/server.rs`, `engine/live.rs`, `engine/server/{launcher,stock,scheduled,track_media}.rs`, `engine/live/mixer.rs`
- `apps/blue-gpui/src/project/playback.rs`
- `openspec/electron-parity.md` and the `host-execution`, `desktop-workbench` and `csd-generation` evidence files

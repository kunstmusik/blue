# Design: Shared-session meters, routing control writes and live mixer/Orchestra limits

## Electron UI reference

Baseline source: `packages/blue-app/src/renderer/stores/meter-store.ts` (`processMeterFrame`), with `packages/blue-engine-client/src/engine-client.ts` (`subscribeMeters`) and `packages/blue-engine-client/src/meter-codec.ts` (`decodeMeterFrame`) at `a5a6aa75a6eba99742b40f85e5cf3a13365462bd`. No live screenshot capture of Electron or GPUI meters on shared playback was taken for this change; parity rests on source comparison and headless tests, and matched screenshots remain a follow-up check.

- Electron subscribes to `engine.meters` on the same PUB socket as `engine.state` while a meter listener exists, maps each frame entry to a strip through `csdKeyToStripId`, skips keys without a strip, and drops a frame whose sequence does not advance or whose binding revision differs.
- Intended differences:
  - Electron's codec clamps negative or non-finite values to zero and tolerates trailing bytes. The Rust host keeps its existing strict meter rule (`decode_levels`, `meter_reply`) and retires readings on any defect so no old level stays live.
  - Rust subscribes for the life of the peer instead of on the first listener: PUB is advisory and the endpoint is private to one engine.
  - Live-mixer route meters (`route_<slot>_<incarnation>` keys) are not mapped to strips in this change. A session whose orchestra exposes only route meters reports meters unavailable.

## Constitution and license review

All changes are original Rust implementations inside the existing GPL-3.0-or-later repository scope (`rust/crates/blue-data`, `rust/crates/blue-host`, `apps/blue-gpui`). No C++ change, new runtime, build or packaging dependency, third-party code or bundled asset is introduced, so the license inventories and notices are unchanged. Wire layouts follow the repository's own `native/blue-engine/src/ipc/ZmqHandler.cpp`, `engine/CsoundEngine.cpp`, `protocol/MixerRoutingProtocol.{h,cpp}` and `protocol/Protocol.h` directly. Rechecked against Principle IV (meter observations belong to the active run and pass; Stop, Park and supersession invalidate them) and Principle V (IPC changes test success and failure contracts).

## Verified native contracts

### `engine.meters` publication (`ZmqHandler.cpp:1320-1399`, `CsoundEngine.cpp:3053-3292`)

- Published only while the engine is `RUNNING` with a positive sample rate, paced at `sampleRate / 36.0` frames, and only when the compiled orchestra declares `bm_meter_rms_*` or `bm_meter_peak_*` control channels or the live mixer exposes route meters.
- Multipart message: topic `engine.meters`, then `8 + channelCount * (64 + nchnls * 16)` bytes. Header: `seq u32 LE`, `channelCount u16 LE`, `nchnls u16 LE`. Per channel: a 64-byte NUL-padded `csdKey` (truncated to 63 bytes), `nchnls` RMS `f64 LE`, then `nchnls` peak `f64 LE`. Negative or non-finite values are clamped to `0.0` before publication.
- Entries follow `std::map` key order, not host strip order. `nchnls` is the highest declared lane index plus one, or the route meter channel count when larger. Route meters append `route_<slot>_<incarnation>` keys that belong to no `MeterLayout`.
- `mixer-metering-v1` is emitted unconditionally (`Capabilities.cpp:150`). The topic carries no session identity, and each peer's PUB endpoint is private to one engine, so frames cannot cross engines.

### Mixer routing control (`MixerRoutingProtocol.{h,cpp}`, `ZmqHandler.cpp:853-861`)

- `0x4c` payload: fence (`documentIdLength u16`, `documentId`, `engineGeneration u64`, `requestId u64` nonzero, `baseRevision u64`, `desiredRevision u64`), then `token u16`, `incarnation u64` nonzero, `sequence u64` nonzero, `kind u8`, `value f64`.
- `kind`: 0 Send, 1 Level, 2 Pan, 3 Gate, 4 SendGate. Send kinds need `1024 <= token < 2048` and a value in `[0, 1]`. Level, Pan and Gate need `token < 256`; Pan is in `[-1, 1]`; Level is finite dB or negative infinity.
- The reply is the common mixer receipt (`outcome u8`, generation, audible revision, request, desired revision, sample frame, order, detail). A stale base, an automated owner or a retired owner is refused with a typed outcome.

### Verified and deliberately not implemented here

- `MIXER_REVISION_STRING` (`0x45`) and `MIXER_REVISION_NUMERIC` (`0x46`) write one string (at most 4096 bytes) or one finite number to one port of an installed cold owner (`slot < 1024`, port name at most 63 bytes) inside a fence, with at most 32 scoped writes per publication. The Rust port has no parameterized cold owner to write to.
- Cold descriptors on `0x41` and `0x48`: an opcode, an instrument source of at most 65536 bytes, at most 128 numeric and 64 string ports, at most 16 cold stages, 512 sites (two per strip with routing), 2048 chain entries and the bypass flag `0x8000`.
- Live Orchestra (`csound/StockOrchestraRevision.cpp:578-737`): any number of editable banks of 16 addresses (`source target address address+1 address+15`, addresses 1 to 32767, ascending by public target, non-overlapping), a numeric mixer address declared by `;@blue-live-orchestra-mixer`, one `;@blue-live-orchestra-route` per editable instrument exactly when the mixer is declared, and every `instr` accounted for as a bank, a declared helper or the mixer.

## Scoping: what blocks the remaining depth

None of the items below is blocked by C++. Each needs a Rust capability that does not exist yet, so each is recorded as the next change rather than half-built here.

1. Arbitrary and parameterized inserts, and Pre/Post chains on every strip, need a generator that compiles a parameterized effect into a cold descriptor with ports and startup chain tokens, plus the reconciler's control staging, bypass encoding and owner recovery (`packages/blue-app/src/main/live-mixer-reconciliation.ts`). `0x45` and `0x46` land with that work.
2. Live pan and pre-fader Sends: the routed profile requires panning off, empty Pre chains and Sends only on Post sites (`startup_site_count`, `LiveMixerRoutingGraph::valid_fixed_layout`). Lifting that changes generated DSP order and needs opt-in PCM comparison against the ordinary path.
3. Multi-instrument live Orchestra: the Rust Scheduled Score is single-instrument by design (`scheduled_graph`, `ordered_schedule`, piano-roll note attribution), and Electron's layout generator (`packages/blue-data/src/blue-data/live-orchestra-plan.ts`) allocates one bank per instrument on top of a multi-instrument scheduler.
4. Mixer-enabled live Orchestra: the Rust startup emits a named `instr BlueMixer` plus helper score lines, which `readStartup` rejects unless the mixer is numbered, declared and routed, and the Rust orchestra fence requires mixer revision zero.

The existing Orchestra guards stay exactly as they are: one eligible owner, `check_fixed_program`, the reserved `blue` prefix, `seed` and NUL refusals.

## Technical design

### 1. Shared runtime-score meter generation (`blue-data`)

- `runtime_score_csd` takes a metering request (`to_runtime_score_csd_with(shared, metering)`; existing callers keep `false`) and passes it as `OutputLayout.emit_metering`, then copies the orchestra's `meter_binding_map` into `startup`. Live-only input, Scheduled, Stock, TrackMedia and Clips preparation accept the same request.
- Metering follows the ordinary rule: nothing is emitted for a disabled mixer, and the binding map is `MeterBindingMap::for_mixer` for the same snapshot, so a shared layout is the ordinary layout.
- The dependency signature already embeds the orchestra body, so metered and unmetered startups never match each other. Shared candidates are prepared with the same metering decision as the ordinary plan so `matches_plan` and `schedule_matches` keep holding.

### 2. `blue-host` shared meters

- `protocol.rs` adds `METERS_TOPIC = b"engine.meters"` and `MAX_METER_FRAME = 8 + 512 * (64 + 256 * 16)`: 256 layout strips plus 256 route slots, 64-byte keys and `CsoundMaxAudioChannels` lanes. The subscriber socket raises `ZMQ_MAXMSGSIZE` to that ceiling and adds the subscription; the REQ socket is unchanged.
- `EngineConfig.shared_meters: Option<String>` carries the existing `"1:{outputs}:{keys}"` manifest under the same limits (1 to 256 outputs, at most 256 keys of at most 42 `[A-Za-z0-9_]` bytes, at most 4096 lanes). It is rejected as `InvalidInput` together with `ProjectOutput.meter_manifest`, because one pass reads meters through one path.
- New `engine/unix/meters.rs` owns the peer's shared meter state: the parsed layout, per-layout-output lanes, the last valid sequence, a pending window and an unavailable flag. `publish(payload)` validates one frame and `take()` hands the pending window to the next state observation; `retire()` drops everything at a transport transition.
- A frame is valid only when every rule holds; any violation is a defect that retires readings, leaves the sequence unchanged and marks the next observation unavailable, and never returns an error:
  - the sequence is nonzero and greater than the last valid one;
  - `channelCount` is nonzero, `nchnls` equals the layout output count and the payload length is exactly `8 + channelCount * (64 + nchnls * 16)`;
  - every key of the layout appears exactly once; other keys, such as route meters, are skipped;
  - every RMS and peak is finite and non-negative and stays finite as `f32`.
- On success the pending window holds, per layout key in request order, the latest RMS and peak and the greatest peak of all frames since the previous `take()`. That preserves the interval maximum the ordinary window carries, so `MeterPass::publish` keeps its peak hold without change.
- `drain_events` reads the topic, then routes `engine.state` through the existing path and `engine.meters` into a peer-owned buffer that grows to the frame size reported by a truncated read. A frame larger than the current buffer is retired and the next frame arrives complete. Multipart framing errors keep today's `Protocol` error for both topics because a peer that breaks framing is untrusted.
- Each shared state observation gains `meters: Option<MeterWindow>` and `meters_unavailable: bool`, filled by `take()`: `ScheduledState` for Stock, Scheduled and TrackMedia (`stock_state`, `scheduled_state`, `track_media_state` and their pause and resume results) and `ClipSessionState` for Clips and powered Project Audio. Stop, Park, Stop All, completion and session end call `retire()` first, so no reading from before a transition is reported after it. The ordinary `EngineState` and its meter windows keep their existing path unchanged.

### 3. `blue-gpui` shared meters

- `project/playback.rs` prepares the shared score regardless of metering, so `completion.meter_layout` and `completion.shared_score` can both exist, and passes the metering decision into shared preparation. The ordinary `MeterLayout` is the shared layout.
- `server.rs`: `select_shared` loses its metering refusal. Looping still forces the ordinary writer, because loop pass rotation belongs to it. In the shared branch of `Request::perform` the engine config carries `shared_meters` and no ordinary `meter_manifest`, so live Orchestra admission and shared metering coexist.
- The Stock, Scheduled and TrackMedia workers publish readings the way the ordinary loop does: `meters_unavailable` invalidates the pass, a window is published or invalidates on refusal, and every `Observation` carries the pass. Arguments are grouped so no function exceeds seven parameters.
- `server/launcher.rs`: `start_score_with_clips` no longer diverts to the ordinary writer for metering. The launcher's `configure()` passes `shared_meters` for shared sessions and the ordinary manifest only for the ordinary fallback, and the launcher worker publishes readings into its run's observation.
- Pass lifecycle: one `MeterPass` per Score playback stint. A new Score start after Stop or Park on a powered session rotates to `MeterPass::next()`. Stop, Park, Stop All, completion and teardown call `invalidate()` and remove the pass from the observation, so the panel returns to `Idle` and no retired reading can reappear. Peak hold, clear and ballistics stay in the existing display code; `workbench/mixer/meters.rs` and `Player::consume_meters` are unchanged.

### 4. `MIXER_ROUTING_CONTROL`

- `protocol.rs` adds `Request::RouteControl = 0x4c`. `unix/mixer/wire.rs` encodes the control with the native range checks applied before anything is sent, and parses the reply with the existing receipt reader.
- `EngineSession::write_mixer_routing_control(token, kind, value)` resolves the incarnation from the session's current routing status, takes the sequence from the session's monotonic request counter and pins the fence to the audible revision, as Electron's `previewRoute` does. An unknown token is refused without a request.
- Outcomes: `Pending` and `Applied` accept the write. `StaleBase` refreshes the routing status and retries exactly once, because it is a typed deterministic answer. Every other outcome maps to the existing typed delivery error and is never retried on a new engine.
- `apps/blue-gpui`: `Player::preview` resolves a routed Send owner to a Send control target instead of returning `None`. The overlay carries the control values and `Delivery` sends them in target order after ordinary control writes, only while no gate or Send toggle is queued or unconfirmed, so a preview can never overtake a barrier. Preview writes never change history or the committed graph; commit still publishes the routing revision, and a refused write ends the preview with a notice.

## Testing

- `blue-data`: metered and unmetered shared startups for each profile; the binding map equals the ordinary map; unmetered output stays byte-identical; metered and unmetered startups do not match each other.
- `blue-host` unit tests: valid multi-channel frame in arbitrary key order, maximum-size frame, truncation, trailing bytes, wrong output count, duplicate key, missing key, unknown key, non-finite value, non-advancing sequence, frame larger than the current buffer.
- Scripted ZeroMQ peer tests: frames during a Scheduled session reach `scheduled_state()`; a defective frame marks unavailability without ending playback; Park retires readings; live Orchestra and shared meters start together; the `0x4c` wire bytes and each outcome.
- `blue-gpui`: metering no longer forces the ordinary writer; the launcher keeps a shared session with meters; workers publish and retire; Stop and Park clear to `Idle`; replay binds a new pass; routed Send preview writes precede the committed revision and wait for a gate barrier.

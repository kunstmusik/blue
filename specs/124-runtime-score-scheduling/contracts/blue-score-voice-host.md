# Blue Score voice host

Blue Engine owns the musical clock, trigger IDs, and the registry that connects a Score event to its Csound activation. Stock Csound initializes, renders, releases and deinitializes each instrument. The engine registers three Blue opcodes through the public Csound 7 plugin API. It loads the installed library at runtime.

## Compilation and eligibility

The portable compiler marks the bodies of explicitly qualified numeric instruments in the transient Runtime Score orchestra. The native compiler emits a private named instrument alongside each original definition. Only the private copy contains the Blue callbacks. The user’s instrument number stays available for independent score input, including a held note with the same fractional target. The generated copies run before the generated mixer. The marks and private instruments have no representation in project XML, standard Score, disk rendering or Blue Live.

At preparation Blue resolves the private instrument numbers and reserves the per-performance voice table and one dispatch buffer for 32,767 doubles. The performance thread copies only the fields of the current event. Stock `csoundEvent` copies its numeric input synchronously, so the next dispatch can reuse the buffer. A publication referencing an unmarked target is rejected. The portable eligibility check admits the existing two-line `oscili` instrument with direct amplitude and frequency references from `p4` through `p32767` and stereo output via `outs` or `blueMixerOut`. Other instrument and dependency restrictions still apply. Code that inspects the raw Csound event packet, defines its own global instrument dependencies, or changes note lifetimes requires separate qualification.

## Per-note lifecycle

1. Blue reserves one record and queues the due note with the original number of numeric p-fields. The private instrument’s fractional dispatch number identifies the reserved slot. Ordinary instrument inputs cannot collide with it.
2. At initialization and performance, the native entry opcode supplies the authored `p1` and `p2` to the body. The exit opcode restores Csound’s dispatch identity and section clock so a seek or wrap does not move the finite deadline. Csound receives the mapped finite `p3` and the original `p4` onward.
3. A stock score event has no synchronous result. Blue submits an init receipt immediately after the start. The opcode callbacks and Csound’s error count distinguish activation, early self-turnoff and initialization failure. The audio thread submits the pair in order. Independent running Score input enters through Csound’s async queue.
4. Blue validates the performance epoch, slot and generation before requesting release. Its control instrument calls Csound’s ordinary `turnoff` on that one live `Instr` reference. The instrument’s deinit callback invalidates the reference. Terminal records remain reserved until the scheduler acknowledges them. A slot can then be reused with a new generation.

Preparation and orchestra compilation run on the control thread. The performance thread owns mutable voice state from the first boundary through the final block. Reset or teardown invalidates the performance. The wire protocol exposes transport and diagnostics and keeps raw Csound references inside the sidecar.

The clip launcher shares the scheduling and lifecycle API. The Clips orchestra’s v2 marker identifies instruments that receive notes directly. A Blue-owned opcode records each instance of the compiled Track or Arrangement instrument for scoped release. The `runtime-score-clips-v5` engine capability carries the launch grid, independent entry mode and owning Track key. The private instrument copies above apply to timeline Score reconciliation. [Clips playback contract](../../125-clips-scene-authoring/contracts/authoring-and-placement.md)

## Qualification

See the [shared engine contract](../../129-shared-score-clips-playback/contracts/engine.md) for desktop playback. The original Score-only test profile is macOS arm64 with double-precision stock Csound 7.0.0, stereo 48 kHz, 64-frame blocks and the null DAC backend. Stock Csound stores the numeric event count in a signed 16-bit field. The host therefore accepts 3–32,767 finite numeric p-fields per note, including `p1`–`p3`. The scheduler separately admits up to 64 due starts per block and 4,096 voice records. [Csound 7.0.0 numeric event implementation](https://github.com/csound/csound/blob/7.0.0/Top/csound_events.c#L35-L50)

The app selects ordinary Score playback for a missing SDK-enabled sidecar, incompatible stock APIs, unsupported startup modes or unqualified project content. Blue Live MIDI, cells and Repeat use the dedicated Blue Live performance. [Native implementation](../../../native/blue-engine/src/csound/RuntimeScoreHost.cpp) · [Csound plugin SDK](https://github.com/csound/csound/blob/7.0.0/include/csdl.h) · [Csound turnoff](https://csound.com/manual/opcodes/turnoff/) · [Verification](../quickstart.md#blue-owned-host-on-stock-csound)

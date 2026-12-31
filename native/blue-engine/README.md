# blue-engine

A C++ audio engine wrapping Csound's C API, controlled via ZeroMQ commands with shared memory exposed as a fast read mirror of native Csound control channels.

Blue Engine is maintained as native source within the Blue Electron monorepo.
Build it through the private `@blue/engine-native` pnpm workspace package.
The application uses the verified workspace artifact in development and the
bundled resource in installed builds; a system-installed `blue-engine` is not
required or searched for.

See [Blue Engine playback and live edits](../../docs/blue-engine.md) for the
control and audio paths, Score and Clips ownership, Csound opcode and instrument
instances, effect lifetimes, and which project edits require a new program.

## Runtime Requirements

- **Csound 7** - Desktop staging and engine-backed audio operations load the library dynamically. Blue can open and edit projects without the runtime.
  - macOS: Install from [csound.com](https://csound.com/download.html) or `brew install csound`
  - Windows: Install from [csound.com](https://csound.com/download.html)
  - Linux: `sudo apt install csound` or equivalent

On Windows, automatic discovery tries `csound7_64.dll` in the `Csound7`,
`Csound7_x64`, and `Csound` directories under `%ProgramFiles%`, then falls back
to `csound64.dll` in those directories for older Csound 7 installations.
This follows the DLL rename in [Csound PR #3472](https://github.com/csound/csound/pull/3472)
(merge revision `458626bf1b972bcdef047f4721b364bdf210df7e`). Both names must
provide the Csound 7 API; Csound 6 remains unsupported. `--csound-library` and
`LIBCSOUND_PATH` continue to select one library explicitly.

## Build Dependencies

- Node.js and pnpm as listed in the [workspace prerequisites](../../README.md#prerequisites)
- CMake 3.21 or newer
- A supported C/C++ toolchain
- On macOS and Linux, autoconf, autoconf-archive, automake and libtool for the pinned static libsodium build
- Csound 7 plugin headers (`csdl.h` and `version.h`) for the voice host and live mixer.
  A minimal sidecar can build without them. Desktop Score and Clips use the shared
  host even for an intact Csound Score without Tracks.

The first native build automatically bootstraps the committed vcpkg baseline
into the ignored `native/blue-engine/.vcpkg/` directory. Set `VCPKG_ROOT` only
when you want to use an already-bootstrapped checkout, such as a CI cache.

Linux release artifacts are built on Ubuntu 22.04 with a maximum required
glibc symbol version of 2.35. The verifier reports the floor and rejects a
higher version in CI; local builds may require a newer version.
This baseline targets contemporary Debian/Ubuntu, Arch/Manjaro, and
Fedora/RHEL-family distributions; the AppImage does not require FUSE 2 and can
also run through its extract-and-run path.

ZeroMQ and its distributable dependencies are acquired through the committed
vcpkg manifest and statically linked. Do not rely on Homebrew, apt, a global
vcpkg installation, or shared ZeroMQ libraries for release artifacts.

## Building

```bash
pnpm install
pnpm --filter @blue/engine-native build
```

The verified executable and manifest are written to
`dist/<platform>-<arch>/`. From the repository root, `pnpm build` builds this
package before `@blue/app`. No `VCPKG_ROOT` configuration is required for a
normal developer checkout; the first build requires network access to acquire
the pinned vcpkg source and native dependencies.

Check the built executable with `--probe-csound --json`. Look for
`csound.runtimeScoreHost` equal to `available` and `live-mixer-v2` in
`engine.features`. A top-level `ready: true` confirms library readiness only.
CMake rediscovers the SDK if cached headers disappear. For a nonstandard
installation set `CMAKE_INCLUDE_PATH` to the directory containing `csdl.h`
and `version.h`. Desktop Release builds require the Csound 7 SDK. The
runtime-only measurement job passes `--allow-missing-csound-sdk` to build
a minimal sidecar without desktop features.

Run `pnpm --filter @blue/app engine:stage` to check the actual packaging copy.
The [staging script](../../packages/blue-app/scripts/stage-blue-engine.mjs)
requires an available voice host, shared playback including stock Scores,
live mixer effects including private instruments, dynamic mixer routing,
and live Orchestra body and structural revisions. Set `LIBCSOUND_PATH` if
automatic library selection does not find the intended Csound installation.

### Build Options

| Option                     | Default | Description                                                     |
| -------------------------- | ------- | --------------------------------------------------------------- |
| `USE_PERFORMANCE_TRACKING` | OFF     | Compile bounded runtime performance diagnostics into the engine |
| `BUILD_EXAMPLES`           | OFF     | Build standalone protocol examples                              |

## Real-time audio scheduling

By default, Blue requests real-time scheduling for the thread that feeds an
open Csound audio device. This applies to Score, Blue Live and Shared playback
across backends. Set `BLUE_ENGINE_DISABLE_THREAD_PRIORITY_ELEVATION=1` when
launching Blue or the native engine to opt out. The engine also accepts
`--disable-thread-priority-elevation`. The former experimental
`BLUE_ENGINE_AUHAL_REALTIME` variable has no effect.

After Csound starts, Blue checks the active device state and normalized buffer
size. Output sets the period in duplex mode. A live input alone can also pace
processing. File-only renders, disabled I/O, the null driver and dummy fallback
are excluded. Blue also skips elevation when Csound uses its own realtime mode
or multiple performers, or when the Csound 7 SDK or required runtime information
is unavailable.

- **macOS** requests a Mach time constraint. The period and deadline use the
  software block in frames divided by sample rate. The nominal computation
  allowance is one quarter of that period. The hardware period can differ.
  If macOS rejects the request, Blue tries a user-interactive QoS override.
- **Windows** registers the thread with MMCSS under Pro Audio and requests
  high relative priority. If registration fails, Blue tries
  `THREAD_PRIORITY_HIGHEST`.
- **Linux** requests the lowest `SCHED_RR` priority from `SCHED_OTHER`, leaving
  room for higher-priority audio server and driver threads. If denied, Blue
  tries a per-thread nice value of −10. Existing nonstandard policies are
  preserved. The kernel enforces the user's scheduling permissions.

Playback continues if the OS declines elevation. Each performing thread
releases its policy before final publication and teardown, including on live
recompile. A replacement thread checks eligibility again. The engine logs
the policy and restore result under `[ThreadPriority]` (zero means success).
On macOS, the two priority samples cover loop entry and exit only.

User opcodes and live edits can still block or exceed the audio budget.
Validate PCM continuity and hardware timing separately with the
[CoreAudio capture procedure](../../docs/performance-testing.md#macos-coreaudio-capture).

## Running

Use a matching Rust or Electron desktop build to launch the server. For a
manual macOS or Linux IPC session, use a private directory and remove it
after the client and server exit.

```sh
dir=$(mktemp -d) || exit 1
./blue-engine --control-endpoint "ipc://$dir/control" --pub-endpoint "ipc://$dir/events" --disable-shared-memory
```

Windows uses IPv4 loopback TCP. Both sockets require [ZeroMQ CURVE](https://libzmq.readthedocs.io/en/latest/zmq_curve.html)
and a [ZAP](https://rfc.zeromq.org/spec/27/) allowlist of one client. The Rust
client library must provide CURVE in libzmq 4.3.5. Rebuild the sidecar and
clients together. Legacy plaintext TCP launches fail, including the bare
server command. Private IPC and one-shot services need no keys.

- Generate fresh server and client key pairs per launch. Pass two distinct
  `tcp://127.0.0.1:<port>` endpoints or use `--port` and `--pub-port`.
- With `--curve-stdin-v1`, write exactly 40 ASCII Z85 bytes of server secret
  followed by 40 ASCII Z85 bytes of client public key to the child's private
  stdin, then close it. Send no newline or NUL. Keep keys out of arguments,
  environment, logs and shared memory.
- Pin the server public key and set the client key pair on every REQ and SUB
  socket before connect. The launch name remains a separate ownership check.
  A client that cannot authenticate must stop and reap its child.
- For shared memory use a unique `--shm` name per instance. POSIX shared
  memory objects are owner-only.

### Csound runtime one-shot services

The same executable also owns the application Csound boundary for discovery and
offline work. These modes do not start ZeroMQ and exit after one request:

```bash
# Probe the selected Csound library and print one JSON document.
./blue-engine --probe-csound --json [--csound-library /absolute/path]

# Add the opcodes of that library to the probe report.
./blue-engine --probe-csound --json --opcodes [--csound-library /absolute/path]

# Enumerate modules; add one selected module to query only that backend's devices.
./blue-engine --list-io --json [--audio-module pa_bl] [--midi-module portmidi]

# Run a registered Csound utility without a shell.
./blue-engine --run-utility sndinfo -- path/to/file.aif

# Compile and perform an argument-driven Csound workload without a shell.
./blue-engine --run-csound -- -n path/to/workload.csd
```

The desktop passes `--run-csound --csound-owner-pid <pid> -- ...`. The engine
verifies its direct parent before loading Csound and exits on owner loss. Launch
directly or through a wrapper that replaces itself with the engine. Older builds
ignore the server's `--owner-pid` during one-shot work and reject the dedicated
option. Upgrade both binaries together. Independent CLI runs can omit ownership.

`--opcodes` adds an `opcodes` array to the probe report. Each item has `name`,
`outputs`, `inputs` (Csound type codes, empty when Csound gives none) and
`deprecated`. There is one item per form, so a name can repeat. The list
includes deprecated and internal entries, and the opcodes of installed plugins. No performance starts and no device
opens. If Csound cannot list its opcodes, the report has `opcodesError` instead
of `opcodes` and the exit code is 65, or 2 if the library did not load.
`csound-opcodes-v1` is advertised when the loaded library can list opcodes.
Check for it with the ordinary probe first, because an older engine rejects
`--opcodes`.

`csound-io-v1`, `csound-utility-v1`, and `csound-performance-v1` are advertised
in the capabilities report. The application checks those feature names before
dispatching a request. Discovery JSON is written only to stdout; Csound
messages and diagnostics remain on stderr so warnings cannot corrupt the
machine-readable response. Empty device arrays are successful results.

### Environment Variables

| Variable         | Description                      |
| ---------------- | -------------------------------- |
| `LIBCSOUND_PATH` | Override Csound library location |

Set `BLUE_ENGINE_REPORT_PROGRESS=1` for `--run-csound` to receive
`BLUE_PROGRESS <microseconds>` lines on stdout. The first value is zero after
successful startup. Subsequent values count completed audio blocks at the active
sample rate, approximately every 40 ms of rendered audio and at completion.
This clock excludes device latency. Reports are best effort and may be dropped
when a pipe is full or cannot be configured for nonblocking writes. Drain stderr
separately for diagnostics and use the process exit status to detect completion.
With progress enabled, a nonzero Csound error count or an unavailable
`csoundErrCnt` also yields a failing exit status, even at end of score.

#### One-shot mixer meters

A host can opt in per `--run-csound` process by passing
`BLUE_ENGINE_METER_REQUEST=1:<nchnls>:<key>,<key>,...` and assigning the
writable end of a dedicated pipe to the child's stdin slot. A connected
private Unix stream socket pair also works. The host closes its copy of the
child endpoint after launch and owns the read end. The engine verifies the
endpoint type, marks it non-inheritable and uses nonblocking writes. On Windows
the supplied pipe must support `PIPE_NOWAIT`. An
unsupported handle or platform leaves the ordinary performance enabled. The
handle stays open through process exit. This stream uses neither stdout nor
stderr. The server-mode `engine.meters` stream keeps its existing protocol.

Version 1 uses ASCII with no spaces. The decimal output count has no leading
zeros. The request contains 1–256 unique strip keys and 1–256 outputs with at
most 4,096 strip/output pairs. Keys contain 1–42 characters from
`[A-Za-z0-9_]`. The strip order comes from the matching CSD compilation map.
The request is at most 11,013 bytes, excluding the environment terminator.
Upon binding the requested outputs the engine echoes the exact request
followed by a single LF byte. The host must match that header before accepting
frames. Older engines, malformed requests and unavailable bindings produce no
version confirmation. Missing controls, an output-count mismatch, or missing
or invalid effective Csound full scale disables the entire version 1 stream.

After the header, each fixed-size frame contains a little-endian unsigned
64-bit sequence followed by a little-endian IEEE 754 binary32 RMS and peak
pair for each strip/output combination. Values are interleaved RMS then peak,
strip-major, in ascending zero-based output order within a strip. There are
exactly `16 + 8 * strip_count * nchnls` bytes per frame, including an eight-byte
trailer containing the bitwise complement of the sequence in little-endian
order. A mismatched trailer invalidates the stream. Window numbering begins
at 1 in each process. Frame sequences increase strictly and may skip.

The engine samples completed Csound meter windows, every
`ceil(sr / (30 * ksmps))` completed blocks. The engine divides each
measurement by effective positive Csound `0dBFS` once. Unity represents
full scale and values above 1 represent overload. A window with a nonfinite,
negative or unrepresentable value is skipped. During congestion, the latest
RMS and highest peak in each lane are retained in bounded storage until they
can be handed to the sender. No Csound callback writes to the stream. Delivery
is best effort. A stalled reader cannot delay playback or teardown, and a
trailing partial header or frame is discarded. Use ordinary diagnostics,
progress and exit status even when metering is unavailable.

## Testing

```bash
pnpm --filter @blue/engine-native test
pnpm --filter @blue/engine-native test:profiling
pnpm --filter @blue/engine-native test:integration
```

Unit tests do not require Csound. The integration suite requires Csound 7.

## Optional live Mixer capacity experiment

Use a separate Release build tree with the Csound 7 SDK and append
`-DBLUE_EXPERIMENT_MIXER_STORAGE=ON` to the normal CMake configuration.
Build the two targets explicitly. On a single-configuration generator run

```sh
cmake --build "$build" --target mixer_storage_16 mixer_storage_32
"$build/tests/cpp/mixer_storage_16"
"$build/tests/cpp/mixer_storage_32"
```

Add `--measure` to an executable for the longer timing run. Use a fresh
process for each run. Exit 77 means the required runtime is unavailable.
The test executables use private protocol headers and silent Csound blocks.
Neither is a Blue Engine server. Keep the shipping bank at sixteen.
See the [measurements and limits](../../openspec/specs/host-execution/evidence.md#phase-303d-runtime-storage-experiment).

## Channel Model

- Orchestra code should use standard Csound channel exports such as `chnexport`.
- `CREATE_CHANNEL` and `SET_CHANNEL` stage values before compile and write through to native Csound control channels after compile.
- `GET_CHANNEL` returns the current live channel value when available, falling back to staged values before export.
- `GET_SHM_NAME` exposes the shared-memory mirror for fast external reads.
- Manual writes to an enabled automated channel are rejected while playback is running.

## Protocol

Binary protocol over two ZeroMQ transports:

- REQ/REP control socket for commands and polling snapshots.
- PUB/SUB event socket for engine lifecycle snapshots.

### Request Format

```
┌──────────┬──────────┬─────────────────┐
│ cmd (1B) │ len (4B) │ payload (varlen)│
└──────────┴──────────┴─────────────────┘
```

### Response Format

```
┌────────────┬──────────┬─────────────────┐
│ status (1B)│ len (4B) │ payload (varlen)│
└────────────┴──────────┴─────────────────┘
```

### Commands

| Code | Command                  | Payload (request)                                                                                                                                                     |
| ---- | ------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| 0x01 | CREATE_ENGINE            | empty or fresh 16-byte writer nonce for `batch-gate-writes-v1`                                                                                                        |
| 0x02 | COMPILE_ORC              | orchestra string (UTF-8)                                                                                                                                              |
| 0x03 | READ_SCORE               | score string (UTF-8)                                                                                                                                                  |
| 0x04 | SET_OPTION               | option string (UTF-8)                                                                                                                                                 |
| 0x05 | START                    | empty or fresh 16-byte writer nonce for `batch-gate-writes-v1`                                                                                                        |
| 0x06 | STOP                     | none                                                                                                                                                                  |
| 0x07 | DESTROY_ENGINE           | none                                                                                                                                                                  |
| 0x08 | GET_ENGINE_STATE         | none (response: JSON state snapshot)                                                                                                                                  |
| 0x09 | GET_CAPABILITIES         | none (response: immutable engine/protocol/features JSON)                                                                                                              |
| 0x0a | CREATE_OWNED_ENGINE      | 16-byte writer nonce followed by the expected launch name. A mismatch rejects creation.                                                                               |
| 0x0b | START_QUALIFIED          | Owned writer nonce and the complete ordinary control seed list. Requires `qualified-ordinary-start-v1`.                                                               |
| 0x0c | PREPARE_METER_WINDOWS    | Version 1 ASCII meter layout. Requires `ordinary-meter-windows-v1`.                                                                                                   |
| 0x0d | READ_METER_WINDOWS       | Pass identity and acknowledged window sequence. Requires `ordinary-meter-windows-v1`.                                                                                 |
| 0x10 | SET_CHANNEL              | `name\0` + double value (8B)                                                                                                                                          |
| 0x11 | GET_CHANNEL              | `name\0` (response: double value)                                                                                                                                     |
| 0x12 | CREATE_CHANNEL           | `name\0` + initial double value (8B)                                                                                                                                  |
| 0x13 | GET_SHM_NAME             | empty for the mirror name, or `launch-name-v1` for the prefixed launch name when available                                                                            |
| 0x14 | BATCH_SET_CHANNELS       | count (u16-le) and packed name/value entries (feature `batch-channels-v1`)                                                                                            |
| 0x15 | BATCH_GET_CHANNELS       | count (u16-le) and packed names (feature `batch-channels-v1`)                                                                                                         |
| 0x16 | ORDERED_GATE_WRITE       | writer nonce (16B), positive write ID (u64-le), optional BATCH_SET_CHANNELS payload (feature `batch-gate-writes-v1`)                                                  |
| 0x20 | CREATE_AUTOMATION        | `channel\0` + curve(1B) + enabled(1B) + resolutionLength(u32-le) + canonical resolution text (UTF-8) + n_points(u32-le) + points(time,value) pairs (16B each, f64-le) |
| 0x21 | UPDATE_AUTOMATION        | same payload as CREATE_AUTOMATION                                                                                                                                     |
| 0x22 | DELETE_AUTOMATION        | `channel\0`                                                                                                                                                           |
| 0x23 | ENABLE_AUTOMATION        | `channel\0`                                                                                                                                                           |
| 0x24 | DISABLE_AUTOMATION       | `channel\0`                                                                                                                                                           |
| 0x25 | LIST_AUTOMATIONS         | none (response: count + entries)                                                                                                                                      |
| 0x26 | CLEAR_AUTOMATIONS        | none                                                                                                                                                                  |
| 0x27 | BATCH_CREATE_AUTOMATIONS | `count(u16-le)` + packed automation entries (feature `batch-automations-v1`)                                                                                          |
| 0x28 | BATCH_UPDATE_AUTOMATIONS | `count(u16-le)` + packed automation entries (feature `batch-automations-v1`)                                                                                          |
| 0x30 | RUNTIME_SCORE_STATUS     | readiness, owned command lookup, abandon-if-unseen command lookup, or exact revision lookup (feature `runtime-score-v6`)                                              |
| 0x31 | RUNTIME_SCORE_PUBLISH    | `owner(16B)` + `revision(u64-le)` + `expectedAppliedRevision(u64-le)` + `endBeat(f64)` + `tailSeconds(f64)` + tempo + events + automation batch                       |
| 0x32 | RUNTIME_SCORE_CONTROL    | `owner(16B)` + `commandId(u64-le)` + `requiredAppliedRevision(u64-le)` + `kind(u8)` + kind-specific parameters                                                        |
| 0x33 | RUNTIME_SCORE_RETIRE     | `owner(16B)`                                                                                                                                                          |

`GET_SHM_NAME` with an empty request returns the name of the shared-memory mirror.
The `launch-name-v1` query can return `launch-name-v1:<name>` even when the mirror is
disabled. The client uses this identity before creating an engine on a TCP endpoint.

### Clips, shared playback, live mixer and live Orchestra commands

Negotiate features before sending these additive protocol v2 requests.
[Protocol.h](src/protocol/Protocol.h) assigns the codes. The TypeScript codecs
describe the [standalone](../../packages/blue-engine-client/src/runtime-score-protocol.ts),
[shared](../../packages/blue-engine-client/src/runtime-score-shared-protocol.ts) and
[mixer](../../packages/blue-engine-client/src/mixer-revision-protocol.ts) payloads.
See the [Orchestra codec](../../packages/blue-engine-client/src/orchestra-revision-protocol.ts)
for body replacements and structural transactions.

| Code | Command                      | Purpose                                                     |
| ---- | ---------------------------- | ----------------------------------------------------------- |
| 0x34 | RUNTIME_SCORE_CLIPS_STATUS   | Standalone Clips readiness and playback status              |
| 0x35 | RUNTIME_SCORE_CLIPS_FEEDBACK | Standalone Clips playback feedback                          |
| 0x36 | RUNTIME_SCORE_SHARED_PUBLISH | Initial or revised shared playback program                  |
| 0x37 | RUNTIME_SCORE_SHARED_CONTROL | Transport and Track source commands                         |
| 0x38 | RUNTIME_SCORE_SHARED_READ    | Readiness, transport, Track sources, results and retirement |
| 0x40 | MIXER_REVISION_STATUS        | Mixer readiness, active chains, ownership and capacity      |
| 0x41 | MIXER_REVISION_PREPARE       | Revision identity, proposed chains and cold descriptors     |
| 0x42 | MIXER_REVISION_PUBLISH       | Submit the prepared revision for block adoption             |
| 0x43 | MIXER_REVISION_CANCEL        | Cancel a prepared or pending revision before adoption       |
| 0x44 | MIXER_REVISION_INSPECT       | Look up the outcome of a specific request                   |
| 0x45 | MIXER_REVISION_STRING        | Write a scoped effect string value                          |
| 0x46 | MIXER_REVISION_NUMERIC       | Write a scoped effect numeric value                         |
| 0x47 | MIXER_ROUTING_STATUS         | Report routing readiness, active graph and capacity         |
| 0x48 | MIXER_ROUTING_PREPARE        | Validate and prepare a proposed mixer graph                 |
| 0x49 | MIXER_ROUTING_PUBLISH        | Submit the prepared graph for block adoption                |
| 0x4A | MIXER_ROUTING_CANCEL         | Cancel a pending graph before adoption                      |
| 0x4B | MIXER_ROUTING_INSPECT        | Look up a routing request outcome                           |
| 0x4C | MIXER_ROUTING_CONTROL        | Write a control scoped to a live route                      |
| 0x50 | ORCHESTRA_REVISION_STATUS    | Report source readiness and revision capacity               |
| 0x51 | ORCHESTRA_REVISION_PREPARE   | Prepare source code and validate routing and owner fences   |
| 0x52 | ORCHESTRA_REVISION_PUBLISH   | Submit the prepared source change for block adoption        |
| 0x53 | ORCHESTRA_REVISION_CANCEL    | Cancel a change that has not yet been adopted               |
| 0x54 | ORCHESTRA_REVISION_INSPECT   | Look up the outcome for an existing request                 |

`live-orchestra-v1` provides private body replacement in a compatible
shared playback session. `live-orchestra-structural-v1` adds installation
and withdrawal at reserved source sites. A worker compiles the private
Csound instrument before publication. The engine checks session and
generation ownership, the applied Orchestra revision, and the Score and
mixer revisions at adoption. A held voice retains its original private
address and route until deinitialization. The engine tracks compiled source
limits separately from active voice leases.

Development and packaged builds negotiate these capabilities when the
runtime and session support them. For the startup layout, operation limits
and verification workflow, see
the [Orchestra engine contract](../../specs/131-dynamic-orchestra-crud/contracts/engine.md)
and [developer guide](../../docs/blue-engine.md#how-live-instrument-edits-reach-csound).

### Ordered Mixer previews

The optional `ordered-mixer-preview-v1` feature qualifies transient scoped
writes across consecutive adoptions. It uses the existing numeric and
string messages. Pending means the write is queued. The audio callback
consumes one entry per block and retains the latest staged request on each
port across moves. A failed adoption restores the previous fence and leaves
a suppressed cancellation queued. Callers use increasing request IDs for
both publications and transient writes and restore the confirmed value
before unrelated changes. An inactive processor cannot receive a restore.
Include the baseline in the next live publication while a preview could
still be queued, and restage the committed value on re-enable. Older engines can still process
committed Mixer edits without offering this preview capability.

### Verify a routed mixer

Check both the [negotiated feature](../../docs/blue-engine.md#negotiate-routing-at-startup)
and the running instance. Require a ready routing status with the expected
generation and audible revision before sending manual control writes. A Send is a
tap at an ordered processing site. A graph change takes effect at one
control block boundary. Removed Subchannels stop processing at that boundary
and Master smooths the output for 10 ms. Undo uses fresh processor state.
Run `test_live_mixer_audio --routing` and the [routing tests](../../specs/132-dynamic-mixer-routing/quickstart.md)
with a matching Csound CLI and library.

### Qualified ordinary startup

A private client checks protocol 2, feature `qualified-ordinary-start-v1` and the launch identity, then uses `CREATE_OWNED_ENGINE`. Configure and compile an ordinary orchestra, submit its decimal automation definitions and read its score. Keep initial channel values out of the pending-write cache. Send the same 16-byte writer nonce followed by a little-endian u16 count (0–4096). Each record is a little-endian u16 length, 1–63 UTF-8 name bytes without NUL and a finite little-endian f64 seed. Names must be unique.

Csound 7 executes global channel declarations during initialization. After `csoundStart`, before any audio block, the engine checks the complete list against native writable control exports and verifies all active curves have destinations and fit the 256 performer slots. It applies the initial values together. A failed qualification retires the initialized instance. A client must discard a failed launch and cannot replay an uncertain start. Use state events and polling to distinguish successful admission from completed performance. Legacy `START` retains its existing behavior.

A peer advertising `qualified-live-mixer-start-v1` also accepts a generated
ordinary live mixer orchestra through this startup. Require the applicable
mixer capabilities separately and confirm the running layout with its
revision status before publishing an edit. Control seeds and ordinary meter
exports still have to qualify before the performer starts.

The optional test pair `BLUE_SHARED_PLAYBACK_TEST_PROFILE=1` and `BLUE_EXAMPLE_MASTER_CAPTURE_PATH` requires double samples and the null backend. `BLUE_EXAMPLE_MASTER_CAPTURE_PACED=1` keeps the null clock for mid-run verification. See the [Rust host tests](../../rust/README.md#verify-ordinary-realtime-automation).

### Ordered mixer gate writes

A client that negotiates `batch-gate-writes-v1` installs a fresh writer nonce
on each successful CREATE_ENGINE or CREATE_OWNED_ENGINE and again on START.
STOP and DESTROY_ENGINE invalidate it. The mixer gate publisher issues one
ordered write at a time per performance,
including each staging batch and the final commit. An empty batch body queries
that exact write and fences it if it has not arrived. A delayed original then
cannot change any channel. Lower IDs and foreign writers cannot enqueue writes.
The handler keeps a bounded receipt ring sized for the channel mailbox plus
32 extra entries. It skips queued writes when reusing slots.

During Blue Live orchestra compilation, the handler keeps the writer and settles
its outstanding requests against the final FIFO position. Drained writes retain
their receipts. Discarded writes are fenced so their payloads cannot reach the
rebuilt channel bindings. This applies even when Csound reports a compile error.

A successful protocol envelope echoes the 24-byte identity followed by one
status byte. Status 0 confirms the complete write drained from the channel
FIFO. Status 1 reports a definitive rejection followed by its UTF-8 diagnostic.
Status 2 confirms a write was fenced before application. Status 3 reports an
expired or foreign identity. Status 4 means the audio thread has yet to drain
the admitted write. Polling sends only the original identity. The mixer verifies
the applied-token channel before confirming the audible vector. On an older
`batch-channels-v1` sidecar, a lost switch can still be confirmed by that echo.
Without either a matching echo or an exact write outcome, the publisher reserves
the bank until performance replacement.

### Engine State Events

The PUB socket emits multipart messages on topic `engine.state` whenever the engine lifecycle changes.

- Frame 1: topic string `engine.state`
- Frame 2: UTF-8 JSON payload

Example payload:

```json
{
  "state": "stopped",
  "stopReason": "completed",
  "engineCreated": true,
  "running": false,
  "sampleFrames": 88200,
  "sampleRate": 44100,
  "ksmps": 64,
  "sequence": 3,
  "passId": 2,
  "csoundErrors": 0,
  "lastError": ""
}
```

`GET_ENGINE_STATE` returns the same JSON schema on the control socket for polling and reconciliation.

The lifecycle `sequence` can stay the same while live `sampleFrames`
advances. `passId` is the starting lifecycle sequence of the current
performance and stays the same until a fresh performance or instance
replacement. A zero pass ID indicates no performance. IDs are scoped to the
current engine process and cannot identify a relaunched process.

The server advertises `ordinary-terminal-v1` when the loaded Csound runtime
provides scoped message diagnostics and the `csoundErrCnt` counter.
`csoundErrors` is the terminal count read from that
instance before reset, or `null` while running or if unavailable. A qualified
ordinary pass that reaches the score end with errors reports `stopReason`
`error`. Failed snapshots also include `failureReason`: `csound-errors` only
when this positive count alone changed completion to failure, or `other`
for every other failure, even if its count is positive. The reason and
count belong to the same `passId`. Keep `lastError` for display. Older
protocol v2 servers omit the reason. Only then can the exact historical
message `Csound reported N performance error(s)` identify a counted
failure, with N equal to the positive terminal count for that pass.

Pre-start owned ordinary `READ_SCORE` rejects a typed Csound error
during synchronous submission, even at a quiet message level. A refused
submission requires a fresh engine instance. Acknowledgement does not certify
future execution of the submitted notes. A repeat requires positive progress
and `completed` with zero Csound errors for the active pass.

### Acknowledged ordinary mixer windows

The server advertises `ordinary-meter-windows-v1` when the loaded Csound runtime
supports reading output count and effective full scale through its double ABI.
After compiling a fresh owned ordinary orchestra, submit the same version 1
ASCII layout used by one-shot metering with `PREPARE_METER_WINDOWS`. An empty
acknowledgement confirms staging. The next `START_QUALIFIED` checks the
compiled output count, finite positive `0dbfs` (including Csound's default
when omitted), and every named RMS and peak output control before performing
any block. A binding failure rejects the start with a diagnostic. A qualified
metered performance requires a stable orchestra.

Poll `READ_METER_WINDOWS` with two little-endian unsigned 64-bit fields,
`passId` and `acknowledgedSequence`. Start with acknowledgement zero. A
successful reply echoes the pass ID and carries a little-endian unsigned
64-bit sequence. A zero sequence means no new observation and ends the
reply. Otherwise the header is followed by three little-endian IEEE 754
binary32 values per lane in the requested strip order, then ascending
zero-based output channel order within each strip.

1. RMS of the latest valid completed window.
2. Peak of that same window.
3. Highest peak across all windows included in the observation.

The window cadence and normalization match the one-shot pipeline. Values
remain linear and peaks can exceed 1.0. Invalid windows do not replace a
valid observation. Withheld windows coalesce into the latest values and
the highest peak. A reply is retained until a read acknowledges its
sequence, so retrying with the previous acknowledgement replays the same
reply after a lost response. Unknown acknowledgements and stale passes
return an error. Final observations remain available after Stop or a natural
terminal result until another performance starts or the instance is
destroyed. The legacy `engine.meters` PUB topic continues to use its existing
format and delivery semantics.

### Status Codes

| Code | Meaning                                |
| ---- | -------------------------------------- |
| 0x00 | OK                                     |
| 0x01 | ERROR (payload contains error message) |

### Automation on Mixer routes

`live-mixer-route-automation-v1` identifies the automation ports on Sends and
Subchannels added during playback. `live-mixer-route-automation-handoff-v1`
adds an ordering guarantee. When a queued manual write clears a previously
held value, the performer refreshes active automation in that same block.
A deleted definition stays deleted. This also covers reassigning a curve
before the previous release drains. Commands and payloads are unchanged.

An engine advertising `live-mixer-startup-send-automation-v1` also exposes
`blue_route_send_<token>_<incarnation>` for Sends in the initial routed
Mixer graph. For a fresh shared launch, a host can stage the definition in
the automation store before starting performance. Check routing readiness,
generation and revision before subsequent control writes. Qualified
ordinary startup still accepts only its existing writable Csound targets.
An accepted revision keeps the same target for a retained Send. Removing
it retires the endpoint. A replacement uses its own incarnation. The same
automation ownership and handoff rules apply. Hosts must check this feature
and the existing automation and handoff capabilities before using a startup
target. A shared session also needs its transport clock.

Use a fresh instance when replacing a routed orchestra. Recompiling another
routed Mixer on the same stopped instance requires deleting its route
definitions first, including disabled ones. Otherwise the next graph might
reuse a token still addressed by the previous curve. This restriction
leaves ordinary global automation intact.

### Automation protocol version

Automation decimal resolution is part of protocol version 2 and is advertised
by the `automation-decimal-v1` capability. `CREATE_AUTOMATION` and
`UPDATE_AUTOMATION` use the same payload shape:

```
channel\0 + curve (1B) + enabled (1B) +
resolutionLength (u32 little-endian) + canonical ASCII resolution +
n_points (u32 little-endian) + n_points × (time f64 little-endian, value f64 little-endian)
```

The resolution is an exact Java-compatible decimal string. It is not a binary
floating-point value and there are no behavioral `resolutionScale` or
`highPrecision` fields. Automation times, values, bounds, and channel values
remain binary64.

### Runtime Score v6 (`runtime-score-v6`)

`GET_CAPABILITIES` advertises `runtime-score-v6` as an additive capability on
protocol version 2. `--probe-csound --json` separately reports the Blue
voice host's availability with the selected Csound library in `csound.runtimeScoreHost`
(`available`, `not-present`, `incompatible-abi`, or
`unsupported-mode`), and `RUNTIME_SCORE_STATUS` (`0x30`) reports live
session readiness (`ready`, `no-engine`, `no-extension`,
`incompatible-extension`, `unsupported-session`, or `unqualified`).

The companion capability `runtime-score-channel-order-v1` orders queued writes to Score-owned mixer parameters. Revisions changing those parameters wait for the audio thread to consume their earlier writes. Current Blue clients require both capabilities for Runtime Score playback. The additional `runtime-score-wide-pfields-v1` capability permits individual notes with more than 64 fields. The original v6 encoding still applies to every note an earlier sidecar accepted.

In shared playback, a new `FromStart` Clip launch restarts the addressed
Tracks together, even when a Track already plays the same prepared instance.
Repeating that command cannot restart playback. A retry reuses the result or
returns an expired identity. A rejected launch preserves the current voices.
Other Tracks keep their current source and clock.

The optional `runtime-score-shared-launcher-automation-v1` feature permits
candidate-body flag `0x80` on a shared Project publication with positioned
Clips, one enabled automation lane and no fixed writes. Repeat the flag on
each eligible refresh. The lane follows the Mixer beat during Clips and Score
playback and while parked, including managed input before launch. Park holds
the current project beat. Unmarked publications retain Score-only
automation. Stock Score and audition stages cannot request this clock.

The optional `runtime-score-shared-pending-fence-v1` capability protects
a change against a pending reservation crossing after observation. With
RESERVE flag `0x04`, append one little-endian u64 per change after all
ordinary member bytes, in order. Zero leaves a member unguarded. At least
one ID must be nonzero. STOP_CLIP can append a single nonzero u64 after
the instance. Each nonzero ID must precede this command and still own
the corresponding pending Track when consumed. Otherwise the audio
thread rejects the whole command as STALE_SOURCE before mutation. Retry
identity includes the guards. Legacy bytes are unchanged. A client needing
this guard must refuse the action when the feature is absent.

An owned status query can observe a command for same-ID retry or resolve a cancelled command. The latter fences an unseen ID before returning its result, so a delayed seek cannot move the cursor after rollback. See the [wire format](../../specs/124-runtime-score-scheduling/contracts/engine-runtime.md#runtime-score-v6-negotiation-and-wire-format).

Rejected Score revisions retain a typed cause. An exact publication lookup returns
the missing Csound channel name, the applicable start or voice limit, or the
transport, Score or binding failure. The application associates it with the edit
label and keeps the previously applied revision playing.

- **Protocol & bounds**: Multi-byte fields are little-endian with 64-bit unsigned
  identities/frames and binary64 finite timings/p-fields. Wire bounds cap a
  candidate at 4 MiB, 8,192 events, 1,024 tempo points, 32,767 numeric p-fields per event including `p1`–`p3`,
  256 automation channels, 65,536 automation points, 4,096 fixed channel writes, and 60 s drain tail;
  runtime bounds cap 16 pending commands, 32 retained command results, 64 due
  activations per block, 1 loop wrap per block, and 2 retained schedule
  generations, further bounded by the host's reported `maxRecords` (4,096) and
  `maxPfields` (32,767).
- **Supported behavior**: Runs a monotonic engine-frame transport with
  anchor-preserving tempo-map adoption (step and linear BPM segments),
  half-open loop ranges (`[start, end)` with minimum length of one `ksmps`
  quantum), synchronized per-block automation evaluation, bounded immutable
  candidate handoff with off-thread reclamation, and source-scoped voice
  reconciliation (selective release of removed/moved voices, remaining-duration
  retrigger on changed fields, early-release deadline tightening without
  extending initialized durations, and preservation of unaffected same-target
  voices and unrelated live input).
- **Recovery semantics**: Owners `(sessionId, generation)` bind on initial
  publication and rotate on orchestra compilation, failed host preparation, retirement, or restart; foreign or
  retired owners receive `stale-owner` without mutating state. Publications are
  fenced against `expectedAppliedRevision` so deferred or rejected candidates
  keep the prior revision active. Ordered control IDs are recorded in a
  bounded 32-entry result ring (`not-seen`, `admitted`, `applied`, `rejected`,
  `dependency`, `expired`, `stale-owner`) so clients can query
  `RUNTIME_SCORE_STATUS` after transport timeouts and perform at most one
  idempotent retry on `not-seen` without duplicate audible triggers. Dispatch
  or capacity failures increment `failedDispatchCount` and record
  `lastFailedTrigger`/`lastDispatchError` without dropping sounding voices;
  host tracking faults require destroying/resetting the engine instance.
- **Voice ownership.** The original Runtime Score path uses three host opcodes
  and a runtime-only instrument per qualified target. Blue releases the exact
  instance through Csound's `turnoff` opcode. The original instrument entry
  remains available for independent input.
- **Selection.** The older Score-only test profile uses macOS arm64, stereo
  48 kHz, 64-frame blocks and `-+rtaudio=null -odac`. The
  `BLUE_RUNTIME_SCORE_TEST_PROFILE` override affects that path. Standalone Clips
  requires a positive finite sample rate, 1–256 DAC output channels on stock
  Csound 7 and a positive integer control block size. The [layout check](src/csound/RuntimeScoreHost.h)
  protects Csound's fixed `MAXCHNLS` statistics arrays and signed 32-bit
  interleaved sample count. Device capabilities can narrow that range.
  See [sample rates and routing](../../docs/blue-engine.md#sample-rates-and-routing).
  Desktop playback uses [shared readiness](src/engine/CsoundEngine.cpp) instead.
  It requires a compatible double-precision host, a shared program and a valid
  realtime output. The null backend requires `BLUE_SHARED_PLAYBACK_TEST_PROFILE=1`
  for shared tests. See the [shared contract](../../specs/129-shared-score-clips-playback/contracts/engine.md)
  for admission and the [mixer contract](../../specs/130-live-mixer-effects/contracts/mixer-revision.md)
  for edit readiness and adoption.

## Test Clients

Test clients are provided in multiple languages:

- `tests/c/` - C client
- `tests/cpp/` - C++ client
- `tests/python/` - Python client
- `tests/java/` - Java client
- `tests/rust/` - Rust client
- `tests/javascript/` - Node.js client

Each client exercises a common set of 5 tests:

- Test 1: Manual channel updates on exported `freq`/`amp` control channels.
- Test 2: LINEAR automation.
- Test 3: STEP automation.
- Test 4: EXPONENTIAL automation (and basic list/clear operations).
- Test 5: LINEAR automation with a non-zero **resolution** to audibly quantize the parameter.

Most clients accept a `--test=N` flag to run a specific test; see `tests/README.md` and the per-language READMEs under `tests/` for build and usage details.

## License

MIT

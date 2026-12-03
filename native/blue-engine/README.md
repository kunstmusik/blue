# blue-engine

A C++ audio engine wrapping Csound's C API, controlled via ZeroMQ commands with shared memory exposed as a fast read mirror of native Csound control channels.

Blue Engine is maintained as native source within the Blue Electron monorepo.
Build it through the private `@blue/engine-native` pnpm workspace package.
The application uses the verified workspace artifact in development and the
bundled resource in installed builds; a system-installed `blue-engine` is not
required or searched for.

## Runtime Requirements

- **Csound 7** - loaded dynamically at runtime and required only for engine-backed audio operations, not for building or opening Blue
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

### Build Options

| Option                     | Default | Description                                                     |
| -------------------------- | ------- | --------------------------------------------------------------- |
| `USE_PERFORMANCE_TRACKING` | OFF     | Compile bounded runtime performance diagnostics into the engine |
| `BUILD_EXAMPLES`           | OFF     | Build standalone protocol examples                              |

## Running

```bash
./blue-engine [--port 5555] [--pub-port 5556] [--control-endpoint ipc:///tmp/blue-engine-control.ipc] [--pub-endpoint ipc:///tmp/blue-engine-pub.ipc] [--shm blue-engine]
```

- `--port` binds the control-plane REQ/REP socket to IPv4 loopback.
- `--pub-port` binds the engine-state PUB socket to IPv4 loopback and defaults to `port + 1`.
- `--control-endpoint` and `--pub-endpoint` let you bind alternate ZeroMQ transports such as `ipc://...`.
- `ipc` transport works on macOS and Linux, but not on Windows with the current libzmq support model.
- On POSIX, each engine creates an owner-only shared memory object. Concurrent instances
  and standalone restarts after an unclean exit need distinct `--shm` names.

### Csound runtime one-shot services

The same executable also owns the application Csound boundary for discovery and
offline work. These modes do not start ZeroMQ and exit after one request:

```bash
# Probe the selected Csound library and print one JSON document.
./blue-engine --probe-csound --json [--csound-library /absolute/path]

# Enumerate modules; add one selected module to query only that backend's devices.
./blue-engine --list-io --json [--audio-module pa_bl] [--midi-module portmidi]

# Run a registered Csound utility without a shell.
./blue-engine --run-utility sndinfo -- path/to/file.aif

# Compile and perform an argument-driven Csound workload without a shell.
./blue-engine --run-csound -- -n path/to/workload.csd
```

`csound-io-v1`, `csound-utility-v1`, and `csound-performance-v1` are advertised
in the capabilities report. The application checks those feature names before
dispatching a request. Discovery JSON is written only to stdout; Csound
messages and diagnostics remain on stderr so warnings cannot corrupt the
machine-readable response. Empty device arrays are successful results.

### Environment Variables

| Variable         | Description                      |
| ---------------- | -------------------------------- |
| `LIBCSOUND_PATH` | Override Csound library location |

## Testing

```bash
pnpm --filter @blue/engine-native test
pnpm --filter @blue/engine-native test:profiling
pnpm --filter @blue/engine-native test:integration
```

Unit tests do not require Csound. The integration suite requires Csound 7.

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
| 0x10 | SET_CHANNEL              | `name\0` + double value (8B)                                                                                                                                          |
| 0x11 | GET_CHANNEL              | `name\0` (response: double value)                                                                                                                                     |
| 0x12 | CREATE_CHANNEL           | `name\0` + initial double value (8B)                                                                                                                                  |
| 0x13 | GET_SHM_NAME             | none (response: shared memory name as UTF-8)                                                                                                                          |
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

`GET_SHM_NAME` returns a mirror of current scalar control-channel state. It is not the source of truth for channel writes.

### Ordered mixer gate writes

A client that negotiates `batch-gate-writes-v1` installs a fresh writer nonce
on each successful CREATE_ENGINE and START. STOP and DESTROY_ENGINE invalidate
it. The mixer gate publisher issues one ordered write at a time per performance,
including each staging batch and the final commit. An empty batch body queries
that exact write and fences it if it has not arrived. A delayed original then
cannot change any channel. Only the latest write ID is retained. Lower IDs
and foreign writers cannot enqueue writes.

A successful protocol envelope echoes the 24-byte identity followed by one
status byte. Status 0 confirms the complete write drained from the channel
FIFO. Status 1 reports a definitive rejection followed by its UTF-8 diagnostic.
Status 2 confirms a previously unseen write was fenced. Status 3 reports an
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
  "lastError": ""
}
```

`GET_ENGINE_STATE` returns the same JSON schema on the control socket for polling and reconciliation.

### Status Codes

| Code | Meaning                                |
| ---- | -------------------------------------- |
| 0x00 | OK                                     |
| 0x01 | ERROR (payload contains error message) |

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
- **Voice ownership and qualification.** Blue Engine builds three native opcodes with
  the public Csound 7 plugin SDK and registers them on the selected stock library.
  A runtime-only instrument per qualified target reports its actual activation and
  teardown. Blue releases the exact instance through Csound's `turnoff` opcode.
  The original instrument entry remains available for independent input.
- **Build and selection.** CMake detects `csdl.h` in the installed SDK. Set
  `BLUE_CSOUND_INCLUDE_DIR` to its include directory for a nonstandard installation.
  The library is dynamically loaded at playback. The qualified profile is macOS
  arm64, double-precision Csound 7.0.0, stereo 48 kHz, 64-frame blocks and
  `-+rtaudio=null -odac`. Async init, parallel performance, beat mode and
  sample-accurate mode select whole-CSD playback. A build without the plugin
  SDK supports standard Score and Blue Live. `BLUE_RUNTIME_SCORE_TEST_PROFILE=0`
  forces fallback. The test override `1` permits exercising equivalent audio
  settings on other platforms.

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

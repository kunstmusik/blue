## Why

Managed Blue Engine transport in `blue-host` and `apps/blue-gpui` currently targets only macOS and Linux via Unix IPC sockets (`ipc://...`), leaving `Windows transport` as the sole `Missing` release blocker in `openspec/electron-parity.md`. Electron uses loopback TCP (`tcp://127.0.0.1:<controlPort>` and `tcp://127.0.0.1:<pubPort>`) on Windows (`packages/blue-app/src/main/engine-endpoints.ts` and `engine-session.ts`), and `native/blue-engine` already supports `--control-endpoint tcp://127.0.0.1:<port> --pub-endpoint tcp://127.0.0.1:<pubPort>` with 128-bit launch-name matching (`Request::LaunchName`).

## What Changes

- Add `EngineTransport` (`PlatformDefault`, `UnixIpc`, `LoopbackTcp`) to `EngineConfig` (default `PlatformDefault`: `UnixIpc` on macOS/Linux, `LoopbackTcp` on Windows; `LoopbackTcp` selectable on Unix for cross-platform real-engine qualification).
- Enable `blue-host::engine` managed transport and `zmq.rs` dynamic `libzmq 4.3.5` loading on Windows via Win32 `LoadLibraryExW`/`GetProcAddress`/`FreeLibrary` (`kernel32`) and `BCryptGenRandom` (`bcrypt`) with zero new crates.
- Implement loopback-only (`127.0.0.1`) ephemeral TCP port-pair allocation, readiness probing before non-reconnecting `zmq_connect`, `Request::LaunchName` launch-name matching, non-blocking Windows stdout/stderr diagnostic draining (`CREATE_NO_WINDOW`), clean and forced child teardown, and private Track media staging on Windows.
- Enable Windows managed transport discovery and `libzmq` DLL discovery in `apps/blue-gpui/src/engine/server.rs`.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `host-execution`: Loopback TCP managed transport and Windows `libzmq` / process lifecycle.
- `desktop-workbench`: Windows managed transport enablement and `libzmq` DLL discovery.

## Impact

- `rust/crates/blue-host/src/engine*`, `rust/crates/blue-host/tests/loopback_tcp.rs`, and `apps/blue-gpui/src/engine/server.rs`
- **Breaking for direct TCP launchers.** The engine, Rust host and Electron client must upgrade together. Protect control and events with fresh ZeroMQ CURVE identities for each launch. Reject plaintext TCP, including a port-only launch. Private Unix IPC and one-shot modes stay independent.
- Enable the pinned libzmq sodium feature in the native build, distribute the ISC notice and require CURVE in the host library for TCP. No XML or Cargo manifest changes.

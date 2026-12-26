## Context

Electron's `packages/blue-app/src/main/engine-endpoints.ts` and `engine-session.ts` (`fff17d9bf`) allocate a loopback TCP port pair (`tcp://127.0.0.1:<controlPort>` and `tcp://127.0.0.1:<pubPort>`) on Windows and pass them via `--control-endpoint` and `--pub-endpoint` to `blue-engine`. `native/blue-engine` already supports TCP loopback endpoints and checks the launch name via `Request::LaunchName`. Rust currently gates `blue-host::engine::unix` and `zmq.rs` to macOS/Linux IPC sockets only.

## Decisions

### Transport selection

- Add `EngineTransport` (`PlatformDefault`, `#[cfg(unix)] UnixIpc`, `LoopbackTcp`) on `EngineConfig`, defaulting to `PlatformDefault` (`UnixIpc` on macOS/Linux, `LoopbackTcp` on Windows).
- Allow `LoopbackTcp` on Unix so real-engine loopback transport tests execute directly on macOS and Linux CI.

### Windows `libzmq 4.3.5` dynamic loading (`zmq.rs`)

- Keep Unix `dlopen`/`dlsym`/`dlerror`/`dlclose` unchanged.
- On Windows, use `LoadLibraryExW` (`LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS`), `GetProcAddress`, `FreeLibrary`, and `GetLastError` from `kernel32` (stdlib/FFI, zero new crates), normalizing `\\?\` verbatim prefixes and `/` → `\` before loading so sibling DLLs resolve cleanly.
- Reject relative paths and embedded NUL characters on all platforms, and enforce exact `zmq_version == (4, 3, 5)`.
- Check platform-correct `EAGAIN`/`EWOULDBLOCK`/`EINTR` constants (`11`/`11`/`4` on Linux, `35`/`35`/`4` on macOS, `11`/`140`/`4` on Windows MSVC `<errno.h>`).

### Loopback TCP allocation, readiness, and launch-name matching

- Bind two `TcpListener`s simultaneously to `(Ipv4Addr::LOCALHOST, 0)` so `control_port` and `pub_port` are guaranteed distinct, non-zero, and loopback-only (`127.0.0.1`).
- Generate the 128-bit launch identity from `/dev/urandom` on Unix and `BCryptGenRandom` (`BCRYPT_USE_SYSTEM_PREFERRED_RNG`) on Windows.
- Probe both loopback ports via short `TcpStream::connect_timeout` before connecting non-reconnecting ZMQ sockets.
- Identify a mismatched listener via `Request::LaunchName` matching the 128-bit `private.name`, setting `hard_abort` on `WrongPeer` so a mismatched reply terminates startup. This check does not authenticate clients to the engine or protect the event channel.

### Windows child lifecycle and Track staging

- Spawn `blue-engine.exe` with `CREATE_NO_WINDOW` (`0x0800_0000`) and piped stdout/stderr drained by `PeekNamedPipe`-polling background reader threads into a shared `LogTail` ring buffer (`LOG_TAIL = 8192`) with a bounded post-stop drain so descendant processes holding or flooding inherited handles cannot hang teardown.
- `Peer::cleanup()` sends `LaunchName`, `Stop`, and `Destroy` to destroy the Csound instance; Windows `OwnedChild::reap()` then calls `child.kill()` and `child.wait()` directly (no 500 ms spin loop) and joins reader threads.
- Strip Windows `\\?\` verbatim prefixes from `Private::dir` after `canonicalize()` so staged `.orc`/`.probe` and `m*.wav` paths open cleanly in Csound/libsndfile.
- Gate Unix-only `DirBuilderExt::mode(0o700)` and `OpenOptionsExt::mode(0o400)` so private Track media staging compiles cleanly on Windows and removes copied files after child reaping.

### Desktop `libzmq` discovery (`apps/blue-gpui/src/engine/server.rs`)

- Enable `Endpoint::discover` on macOS, Linux, and Windows.
- Check `BLUE_ZMQ_LIBRARY` first, then macOS/Linux system paths, and on Windows check the running executable directory and resolved `blue-engine.exe` directory for `libzmq.dll`, `libzmq-mt-4_3_5.dll`, `libzmq-v143-mt-4_3_5.dll`, and `zmq.dll`.

## UI scope

No visible change. Managed host engine transport runs in `blue-host` and `blue-gpui`'s engine session backend; the existing transport, meters, clips, and Output UI are unchanged.

## Constitution and license review

Original Rust implementation within existing GPL/MIT workspace scopes following MIT Electron `engine-endpoints.ts` and `engine-session.ts`. Zero new crates, zero `Cargo.toml`/`Cargo.lock` changes, zero C++ changes, and zero `.blue` XML format changes.

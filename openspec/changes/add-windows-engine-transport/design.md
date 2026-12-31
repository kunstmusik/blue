## Context

Electron's `packages/blue-app/src/main/engine-endpoints.ts` and `engine-session.ts` (`fff17d9bf`) allocate a loopback TCP port pair (`tcp://127.0.0.1:<controlPort>` and `tcp://127.0.0.1:<pubPort>`) on Windows and pass them via `--control-endpoint` and `--pub-endpoint` to `blue-engine`. `native/blue-engine` already supports TCP loopback endpoints and checks the launch name via `Request::LaunchName`. Before Windows support, the Rust engine worker and `zmq.rs` used macOS/Linux IPC sockets only. The shared [session worker](../../../rust/crates/blue-host/src/engine/session.rs) now uses private IPC by default on macOS and Linux and authenticated loopback TCP on Windows.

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

### Desktop `libzmq` discovery (`apps/blue/src/engine/server.rs`)

- Enable `Endpoint::discover` on macOS, Linux, and Windows.
- Check `BLUE_ZMQ_LIBRARY` first, then macOS/Linux system paths, and on Windows check the running executable directory and resolved `blue-engine.exe` directory for `libzmq.dll`, `libzmq-mt-4_3_5.dll`, `libzmq-v143-mt-4_3_5.dll`, and `zmq.dll`.

## UI scope

No visible change. Managed host engine transport runs in `blue-host` and `blue-gpui`'s engine session backend; the existing transport, meters, clips, and Output UI are unchanged.

### Authenticate both loopback sockets

The private stdin pipe belongs to one child. Before connecting, its parent generates two fresh key pairs using the existing ZeroMQ library. The child reads the server secret and the allowed client public key, then EOF. Both clients pin the server key and configure their own identity before connecting request, replacement and subscriber sockets. The shared C++ handler configures both endpoints before binding and checks the exact client public key through a context-local ZAP responder. Never put credentials in arguments, environment, logs, readiness replies or shared memory. Discard the session on failure or cancellation. Retries create a fresh child and fresh keys.

A bearer token in a command would leave the event channel exposed. The existing cross-platform ZeroMQ bindings provide [CURVE](https://libzmq.readthedocs.io/en/latest/zmq_curve.html) and [ZAP](https://rfc.zeromq.org/spec/27/) on both channels without a new OS transport. Launch-name matching remains a separate ownership check. Refuse unsupported libraries, malformed bootstraps and older TCP launchers without downgrading. The parent bounds startup and reaps a failed child. On macOS and Linux, private IPC stays the default. On Windows, TCP requires a CURVE-capable client DLL. This protects socket traffic from unrelated local peers. It cannot protect against a compromised parent or debugger, prevent port contention, or grant permission to run project code.

## Installed Windows loopback check

The hosted Windows packaging job first runs the existing fresh-profile installer and desktop checks, then uploads the verified EXE. Before the VM retires, use the installed engine and client DLL for the same named Rust host tests as the acoustic matrix. Use explicit paths for the version and revision that were installed. The existing stock Csound setup supplies the runtime. Keep failures visible and check for surviving engine children even after test failures. Never terminate unrelated processes.

This tests the delivered payload with the checkout's Rust host harness. The packaged app separately checks path selection without overrides. GUI playback, physical devices and shipping approval remain separate. No new dependencies or distributed files.

## Constitution and license review

Original work in the existing Rust, MIT engine and engine-client, and GPL-3.0-or-later Electron application scopes. The initial transport changed only Rust. Authentication updates the shared engine and both clients. No new Node service, JS dependency, Rust crate, OS binding or project format change.

The existing [vcpkg baseline](../../../native/blue-engine/vcpkg.json) builds [libzmq 4.3.5](https://github.com/zeromq/libzmq/tree/v4.3.5) with [libsodium 1.0.22](https://github.com/jedisct1/libsodium/tree/1.0.22-RELEASE) statically linked. Its permissive ISC terms require preserving the [copyright and permission notice](../../../LICENSES/libsodium-ISC.txt) in both distributions. Keep the existing MPL source and notice obligations. Unix builds need autoconf, autoconf-archive, automake and libtool. The GPUI host still loads a separately supplied libzmq 4.3.5.

## Phase 419 simultaneous owners

Expand the original two tests to three in the shared verification action. Run two owner sessions at once with identical project, pass and control IDs. Compare independent Master peaks and captured stereo before and after a gain change, then stop one owner, change the survivor and ensure the retired recording stays unchanged. Verify each named result and the exact count. Keep physical driver teardown, installed application input and unrelated-client checks separate. This uses the existing test-only paced capture and the same stock engine and DLL workflow.

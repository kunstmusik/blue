## ADDED Requirements

### Requirement: Loopback TCP managed engine transport

`blue-host::engine` SHALL support loopback TCP (`tcp://127.0.0.1:<port>`) as the default managed engine transport on Windows and as an opt-in transport on Unix, with launch-name matching, bounded log draining, and clean/forced child teardown.

#### Scenario: Loopback port allocation and launch-name matching

- **WHEN** a session starts with `EngineTransport::LoopbackTcp` (or `PlatformDefault` on Windows)
- **THEN** distinct non-zero `127.0.0.1` ports are allocated, readiness is probed before non-reconnecting ZMQ connect, and `Request::LaunchName` checks the expected launch name or aborts with `WrongPeer`

#### Scenario: Windows `libzmq` dynamic loading

- **WHEN** `zmq.rs` loads `libzmq` on Windows
- **THEN** it rejects relative paths and embedded NULs, normalizes verbatim prefixes and path separators, loads via `LoadLibraryExW` with `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS`, and enforces exact version `4.3.5`

#### Scenario: Clean and forced teardown

- **WHEN** a loopback TCP session stops normally or is dropped abruptly
- **THEN** the child process is reaped cleanly without leaving orphan processes and private temporary files are cleaned up

#### Scenario: Windows release qualification

- **WHEN** assessing a Windows release with managed playback
- **THEN** the engine SHALL restrict control and events to the authorized launch in both desktop clients
- **AND** a matching launch name alone SHALL NOT satisfy this requirement

### Requirement: Managed TCP peer authentication

Both desktop clients and Blue Engine SHALL authenticate each other and protect commands, replies and published events on both TCP endpoints with fresh per-launch credentials.

#### Scenario: New launch and reconnection

- **WHEN** starting or retrying a managed TCP session
- **THEN** the parent SHALL bootstrap a fresh server secret and authorized client public key over a private pipe
- **AND** all request and subscription sockets including replacements SHALL pin that launch's server and use the authorized client identity

#### Scenario: Unrelated local client

- **WHEN** a plaintext client or one with another key connects to either port
- **THEN** the engine SHALL refuse the handshake before dispatching commands or delivering events
- **AND** the owner SHALL retain access to both channels

#### Scenario: Authentication unavailable

- **WHEN** credentials are missing, malformed or cannot be delivered, the client library lacks CURVE, or the engine lacks the required handshake
- **THEN** managed TCP startup SHALL fail without a plaintext retry or disclosure of key material
- **AND** private Unix IPC and one-shot execution SHALL remain usable independently

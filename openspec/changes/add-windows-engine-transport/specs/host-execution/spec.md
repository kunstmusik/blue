## ADDED Requirements

### Requirement: Loopback TCP managed engine transport

`blue-host::engine` SHALL support loopback TCP (`tcp://127.0.0.1:<port>`) as the default managed engine transport on Windows and as an opt-in transport on Unix, with peer authentication, bounded log draining, and clean/forced child teardown.

#### Scenario: Loopback port allocation and authentication

- **WHEN** a session starts with `EngineTransport::LoopbackTcp` (or `PlatformDefault` on Windows)
- **THEN** distinct non-zero `127.0.0.1` ports are allocated, readiness is probed before non-reconnecting ZMQ connect, and `Request::LaunchName` authenticates the child or aborts with `WrongPeer`

#### Scenario: Windows `libzmq` dynamic loading

- **WHEN** `zmq.rs` loads `libzmq` on Windows
- **THEN** it rejects relative paths and embedded NULs, normalizes verbatim prefixes and path separators, loads via `LoadLibraryExW` with `LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_DEFAULT_DIRS`, and enforces exact version `4.3.5`

#### Scenario: Clean and forced teardown

- **WHEN** a loopback TCP session stops normally or is dropped abruptly
- **THEN** the child process is reaped cleanly without leaving orphan processes and private temporary files are cleaned up

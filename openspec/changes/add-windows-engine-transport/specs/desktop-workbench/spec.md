## ADDED Requirements

### Requirement: Windows managed transport and DLL discovery

`blue-gpui` SHALL treat Windows as a supported managed engine platform and locate `libzmq 4.3.5` via `BLUE_ZMQ_LIBRARY` or alongside the running executable / resolved engine binary.

#### Scenario: DLL search order on Windows

- **WHEN** `BLUE_ZMQ_LIBRARY` is unset on Windows
- **THEN** `server.rs` checks the executable directory and resolved `blue-engine.exe` directory for `libzmq.dll`, `libzmq-mt-4_3_5.dll`, `libzmq-v143-mt-4_3_5.dll`, and `zmq.dll`

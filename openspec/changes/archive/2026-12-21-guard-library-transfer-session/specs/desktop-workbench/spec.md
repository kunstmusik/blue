## MODIFIED Requirements

### Requirement: Structured BlueSynthBuilder library round trip

Blue SHALL verify transferring two same-name copies of a disposable Unified Libraries `BlueSynthBuilder` instrument with nested groups, nested presets and embedded UDOs through independent editing, recovery, cross-app reopen and offline rendering.

#### Scenario: Independent copies and identities

- **WHEN** two same-name copies of a structured `BlueSynthBuilder` library item are pasted into a project and Copy 1 recalls a nested preset and modifies its embedded UDO
- **THEN** Copy 1 and Copy 2 retain distinct persistent widget and parameter IDs and distinct document-local runtime keys, Copy 2 and the SQLite library original remain unchanged, and undo/redo restores clean savepoints

#### Scenario: Interrupted transfer and recovery

- **WHEN** a library transfer is reserved, interrupted by failure or store reset, or followed by a stale Orchestra context menu
- **THEN** paste stays disabled without falling back to older clipboard content, project state and history remain unchanged, and a subsequent valid transfer succeeds

#### Scenario: Late successful copy after reopening the store

- **WHEN** a successful copy or prefetch completes after the library store has reset or been retired
- **THEN** the result is discarded even if the new library uses the same store revision and the clipboard reservation still matches
- **AND** navigation within the same store session does not invalidate a pending copy

#### Scenario: Cross-app reopen and offline PCM

- **WHEN** live TypeScript reads and re-saves a Rust-canonical two-copy project and Rust compiles the exact re-saved bytes
- **THEN** each instrument keeps its compiled bindings, UDO behavior and score timing in both generation profiles
- **AND** the Electron-side reload can recall contrasting nested presets without changing the sibling

#### Scenario: GPUI reopen and offline PCM

- **WHEN** the separate desktop two-copy project is reopened in GPUI after clearing the clipboard and rendered to disk
- **THEN** persistent IDs survive with fresh runtime keys, CSD matches before and after reopen, and the 32 kHz stereo PCM16 WAV distinguishes Copy 1 (900 Hz, higher peak), Copy 2 (440 Hz, lower peak) and silence windows while leaving project and library bytes unchanged

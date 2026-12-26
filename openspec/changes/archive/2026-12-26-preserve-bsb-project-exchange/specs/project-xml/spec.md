## MODIFIED Requirements

### Requirement: Preserve explicit Java BSB envelope traversal

The shared BSB loaders SHALL retain explicit version 2 linePoint traversal in source order and diagnose descending x at its owning line. The diagnostic MUST explain the risk to older readers. Ordinary unordered Score and Zak lines MUST remain errors.

#### Scenario: Descending segment

- **WHEN** a Java BSB widget contains an explicitly encoded descending segment
- **THEN** the typed points and signed relative displacement survive canonical reload with a warning and without sorting or clamping in Rust and the maintained TypeScript implementation.

#### Scenario: Rehydrate a reported envelope

- **WHEN** an internal editor copy encounters the known traversal warning on a previously admitted envelope
- **THEN** retain authored points and color bytes, leaving unrelated diagnostics fatal.

#### Scenario: Invalid mixed format

- **WHEN** a widget also carries compact legacy points
- **THEN** the load fails atomically.

## ADDED Requirements

### Requirement: Reciprocal widget font persistence

The maintained writers SHALL retain a positive BSB font size exactly when integral rounding would produce zero.

#### Scenario: Small positive font

- **WHEN** a nested Group and Label with 0.25 point fonts pass through both writers
- **THEN** both sizes remain positive and exact after two saves and invalid zero inputs remain errors.

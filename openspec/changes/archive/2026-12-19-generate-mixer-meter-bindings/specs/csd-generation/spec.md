## ADDED Requirements

### Requirement: Optional mixer meter generation

Metered playback generation SHALL expose a deterministic map from compiled source, return and Master meter keys to their original strips and output count, together with matching gated RMS and sample-peak taps.

#### Scenario: Request metered playback

- **WHEN** a caller explicitly requests metering for an enabled mixer in realtime playback or Blue Live generation
- **THEN** the CSD and bindings match TypeScript for ordinary inputs and preserve the original strip assignment when dependency order differs from display order

#### Scenario: Colliding meter prefixes

- **WHEN** two distinct return aliases share a truncated meter prefix and process in reverse dependency order relative to their stored positions
- **THEN** each declaration, binding and tap uses the same uniquely suffixed key for the same return, even where allocating a second time after sorting would swap owners

#### Scenario: Suppress instrumentation

- **WHEN** a caller generates a disk render, requests no meters or uses a disabled mixer
- **THEN** no meter taps or binding map are produced and all previously supported unmetered results and diagnostics are preserved

#### Scenario: Prove independence

- **WHEN** a muted source shares a caption with an active strip, or only its send reaches a soloed bus
- **THEN** each meter taps its own gated output. The audible bus and silent direct output have separate, unambiguous bindings

#### Scenario: Portable parity

- **WHEN** the same project and request are compiled on native Rust, Node WASM and browser WASM
- **THEN** typed results agree without host pointers, runtime document keys or XML changes. Invalid options fail without modifying the document

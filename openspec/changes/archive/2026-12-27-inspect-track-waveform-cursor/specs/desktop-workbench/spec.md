## ADDED Requirements

### Requirement: Track waveform source cursor and downbeat

The selected Track AudioClip editor SHALL let a composer inspect an authorized waveform in source frames and seconds independently of edits, and commit an eligible source start explicitly.

#### Scenario: Locate a frame without trimming

- **WHEN** a composer clicks the plot away from a handle and moves the focused cursor with Left or Right
- **THEN** the readout and source line follow the observed sample grid through zoom and pan without changing history
- **AND** a slip, fade or trim gesture retains its existing ownership and cancellation rules

#### Scenario: Apply a downbeat

- **WHEN** the composer invokes Set Downbeat or focused D at a valid new frame
- **THEN** one reversible typed source edit preserves the opposite authored endpoint or the implicit loop and its duration

#### Scenario: Reject a stale cursor

- **WHEN** the waveform observation, document revision or owning selection changes, or a draft conflicts
- **THEN** the old action cannot trim a replacement or discard pending work

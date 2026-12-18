# Musical Time Specification

## Purpose

Resolve musical positions and durations in one caller-owned context across native Rust, Node WASM and Chromium WASM.

## Requirements

### Requirement: Position and duration conversion

The context MUST resolve Csound beats, elapsed seconds and nearest sample frames. Positions use the active meter and configured time base. Durations use the first meter. Conversion SHALL account for tempo enablement, beat-positioned tempo points, linear ramps and inverse conversion.

#### Scenario: Resolve a position and a span

- **WHEN** a caller resolves bar 2, beat 1, tick 480 at 960 PPQ, 120 BPM, 4/4 and 48 kHz
- **THEN** the result is 4.5 beats, 2.25 seconds and frame 108000, and a four-beat span lasts two seconds.

### Requirement: SMPTE labels

The optional display MUST follow the [SMPTE calculation rules](../../../specs/115-smpte-timecode/public-calculation-basis.md) for rational rates, skipped labels and rollover.

#### Scenario: Drop-frame minute boundary

- **WHEN** a 29.97 drop-frame display advances one frame from 00:00:59;29
- **THEN** it displays 00:01:00;02.

### Requirement: Independent contexts and recoverable errors

The portable interface MUST reject nonfinite inputs, unsafe frame integers, zero sample rates and invalid meter or tempo settings. A rejected call SHALL leave usable contexts unchanged. WASM callers MUST release their own handles.

#### Scenario: Recovery after a failed conversion

- **WHEN** one caller requests an unsafe frame number while two contexts are active
- **THEN** the call fails and both contexts still return their prior results for valid inputs.

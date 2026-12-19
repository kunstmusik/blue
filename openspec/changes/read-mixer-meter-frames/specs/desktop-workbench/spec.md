## ADDED Requirements

### Requirement: Run-scoped mixer observations

For an explicitly started metered project, the desktop SHALL receive real per-output RMS and sample peaks from the same engine performance as the playhead. Meter collection SHALL be bounded and independent of editor history.

#### Scenario: Read a measured signal

- **WHEN** an identified strip plays a known signal followed by silence through the supported engine
- **THEN** the host receives the expected active and silent values for the bound outputs. Progress and diagnostics continue independently

#### Scenario: Calibrate short peaks

- **WHEN** a one-window full-scale burst falls between playhead updates in a project with non-unit full scale
- **THEN** the measured peak reaches unity after normalization and survives coalescing. No progress timer is used as the signal source

#### Scenario: Reject an obsolete report

- **WHEN** the project, compiled binding set, pass or playback run changes, or a frame is corrupt or out of order
- **THEN** the report cannot modify the current values or a different project. A new pass can start at its own first sequence number

#### Scenario: Unavailable meter channel

- **WHEN** a supported unmetered path or a compatible older engine cannot provide readings
- **THEN** the desktop reports metering as unavailable when requested, presents no fabricated samples and preserves the underlying playback outcome

#### Scenario: Stop under pressure

- **WHEN** playback stops, fails, loops or is superseded while meter output is delayed or congested
- **THEN** the process and readers terminate according to the existing lifecycle, old readings clear, and meter congestion cannot block audio progress, a successful loop restart or the UI

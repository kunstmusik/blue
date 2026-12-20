## ADDED Requirements

### Requirement: Prove an assigned curve through an owned engine

An explicit native verification run SHALL start a separate compatible server, play the assigned gain through its exported control, capture measured output without a device and release all resources. It MUST refuse stale, unowned or incompatible sessions.

#### Scenario: Measure gain against a negative control

- **WHEN** a steady sine traverses two known mixer gain plateaus and a ramp
- **THEN** the non-silent capture matches expected gain and disk audio windows within declared tolerances, and applying the same assertion to a fixed-gain control fails
- **AND** an attempted manual write to the automated channel during playback is rejected and cannot replace its curve

#### Scenario: Fail before sound starts

- **WHEN** launch identity, capability, framing, compile, control initialization or score admission fails
- **THEN** the run reports the failed stage, starts no performance and cleans up its own child without sending mutations to another process

#### Scenario: Avoid partially automated sound

- **WHEN** the project needs an unexported control or more active automation slots than the performer supports across all batches
- **THEN** no performance starts, even if individual store writes would have succeeded

#### Scenario: Stop or lose a reply

- **WHEN** the test stops, loses a mutation reply, cancels startup or replaces the run
- **THEN** it discards obsolete results, resolves or retires the uncertain session and reaps the owned process within a bounded interval before another run can use its resources

## MODIFIED Requirements

### Requirement: Single Score Object export

Blue SHALL export a supported single selected Score Object to standalone XML through a scoped destination prompt. Before offering a destination it SHALL check that the authored starts, durations and repeat points of the placement and its stored descendants resolve to the same beats in the project and the standalone reader.

#### Scenario: Scoped operation and verification

- **WHEN** one eligible Score Object is selected and its export destination is confirmed
- **THEN** Blue publishes standalone XML for that placement without mutating project history, replacing an existing file or applying a stale reply

#### Scenario: Standalone timing would change

- **WHEN** any authored placement coordinate is invalid in standalone timing or resolves to a different beat, including within a nested PolyObject
- **THEN** Blue explains the timing conflict before choosing a file, writes nothing and retains the selection, authored data and history

#### Scenario: Meter differs but authored timing agrees

- **WHEN** every placement resolves identically despite different project and standalone meters
- **THEN** export retains the authored units without conversion

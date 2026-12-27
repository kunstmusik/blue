## ADDED Requirements

### Requirement: Pin installed mixed readers during note updates

The host SHALL retain the original reader bindings, media revisions and private paths across note updates and check grant currency before dispatch.

#### Scenario: Retired permission

- **WHEN** access is withdrawn before a mixed loop update
- **THEN** no replacement is submitted, no source is opened and Stop remains available

#### Scenario: Pending mixed command

- **WHEN** the engine has consumed a mixed launch or Stop All reservation that has not crossed yet
- **THEN** a note update waits for the pending Tracks to resolve, Ready and cancellation stay available, and the issued command completes under its accepted graph revision

### Requirement: Preserve issued Clip revisions through crossings

The host SHALL defer graph publication for all refreshable Clips sessions while a control is unconsumed or any Track has a pending reservation. It SHALL validate command effects against the revision that accepted the command and preserve unseen effects for the next caller observation.

#### Scenario: Synth relaunch or Return to Score

- **WHEN** a consumed quantized launch or return still has a pending Track after another member is cancelled
- **THEN** editing an unrelated loop cannot advance the graph revision until the surviving member crosses or is cancelled, and Ready and Stop remain available

#### Scenario: Crossing between observations

- **WHEN** the pre-publication read sees a new command effect since the last worker poll
- **THEN** the host defers publication without consuming the receipt and the worker can observe the effect before retrying

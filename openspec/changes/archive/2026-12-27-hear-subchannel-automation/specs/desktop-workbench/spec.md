## ADDED Requirements

### Requirement: Reconcile Subchannel level and Balance while listening

The desktop SHALL follow a confirmed new Subchannel level and Balance during an eligible ordinary Score. Each parameter SHALL own its own assignment, curve, manual lock and release across history and gate changes.

#### Scenario: Apply curves without restarting

- **WHEN** a composer edits level and Balance on a new Subchannel during a held stereo note, then undoes and redoes a point edit
- **THEN** both channels follow their expected gain at the current playhead in the same pass

#### Scenario: Restore only a confirmed control

- **WHEN** an assignment, release, gate or preview races another operation
- **THEN** a newer or reused owner never receives stale values, and the manual writer returns only after release is confirmed
- **AND** a gesture affecting several controls is delivered together or deferred without partial changes

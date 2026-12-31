## MODIFIED Requirements

### Requirement: Note moves after live control edits

A scheduled note move SHALL compare the graph, bindings and event structure of two snapshots independently of manual control values and gate states that the live writer owns.

#### Scenario: Only control values changed

- **WHEN** a note moves and manual control values or gates differ from the startup snapshot
- **THEN** the candidate is accepted for the running startup and keeps that startup's CSD and dependency signature

#### Scenario: Structure changed

- **WHEN** a note move requires a different installed binding, range, gate order, panning law, instrument body or route
- **THEN** the candidate is refused

#### Scenario: Unapplied source on the same live assignment

- **WHEN** a qualified scheduled live assignment has committed source waiting for explicit Apply and an otherwise eligible note moves
- **THEN** preparation SHALL qualify the move against the fixed startup plan in a detached copy, leaving the sounding definition and the authored document unchanged
- **AND** the move SHALL retain private evidence of the pending body, assignment and revision for a subsequent explicit Apply without serializing it or authorizing a different body at the same revision
- **AND** Apply SHALL still check the current owner, installed program and event dependencies

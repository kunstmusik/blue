## ADDED Requirements

### Requirement: Note moves after live control edits

A scheduled note move SHALL compare the graph, bindings and event structure of two snapshots independently of manual control values and gate states that the live writer owns.

#### Scenario: Only control values changed

- **WHEN** a note moves and manual control values or gates differ from the startup snapshot
- **THEN** the candidate is accepted for the running startup and keeps that startup's CSD and dependency signature

#### Scenario: Structure changed

- **WHEN** a binding, range, gate order, panning law, instrument body or routing also changed
- **THEN** the candidate is refused as before

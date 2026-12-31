## ADDED Requirements

### Requirement: Desktop ownership across clients and revisions

The desktop SHALL isolate incompatible preference formats, preserve shared library interoperability, check ownership before destructive changes and reconcile active playback with accepted edits.

#### Scenario: Alternate applications and edit a composition

- **WHEN** a composer alternates Electron and GPUI on one profile and edits an instrument
- **THEN** both clients retain their settings, the shared library remains accessible and unrelated mixer strips survive

#### Scenario: Edit during playback

- **WHEN** a user edits and undoes a clip while its previous revision is being published
- **THEN** a subsequent launch uses the latest accepted clip or reports a refusal without silently claiming stale audio is current

#### Scenario: Interact with a narrow Score

- **WHEN** the composer narrows the layer header, navigates horizontally during playback or resizes after naming a layer
- **THEN** tempo and layer actions remain reachable, manual navigation suspends follow for that run and the first divider press settles the pending name without resizing

#### Scenario: Save independent geometry

- **WHEN** a window reports a geometry change after another panel updates its split
- **THEN** the unrelated split does not invalidate that window's geometry and earlier events cannot undo Reset Windows

#### Scenario: Publish rendered or imported media

- **WHEN** rendering or validating dropped media finishes after a conflicting change
- **THEN** the desktop refuses an invalid render, protects competing files and prevents a superseded recording from replacing a newer drop

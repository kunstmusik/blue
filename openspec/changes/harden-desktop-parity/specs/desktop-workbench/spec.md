## ADDED Requirements

### Requirement: Desktop ownership across clients and revisions

The desktop SHALL isolate incompatible preference formats, preserve shared library interoperability, check ownership before destructive changes and reconcile active playback with accepted edits.

#### Scenario: Alternate applications and edit a composition

- **WHEN** a composer alternates Electron and GPUI on one profile and edits an instrument
- **THEN** both clients retain their settings, the shared library remains accessible and unrelated mixer strips survive

#### Scenario: Edit during playback

- **WHEN** a user edits and undoes a clip while its previous revision is being published
- **THEN** a subsequent launch uses the latest accepted clip or reports a refusal without silently claiming stale audio is current

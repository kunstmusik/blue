## ADDED Requirements

### Requirement: Reversible score layer properties

Native and WASM documents SHALL accept named, revision-bound edits to layer name, color, mute, solo and supported height without changing unrelated content, order or identities. The desktop SHALL publish a changed edit through one history entry and invalidate stale playback.

#### Scenario: Mute and restore a mixed layer

- **WHEN** the composer changes event flags, saves, undoes and redoes
- **THEN** generated events follow mute and solo scope, clips retain their positions and saved state follows history

#### Scenario: Audio authority

- **WHEN** the mixer is active and a track uses Audio mode
- **THEN** the header changes its linked channel without touching stored event flags and refuses an unlinked change

#### Scenario: Stale or unsupported property

- **WHEN** the target revision is stale, a name is invalid or the requested height is unsupported
- **THEN** the document, pending work and redo state remain unchanged

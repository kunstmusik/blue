# Project Editing Delta

## MODIFIED Requirements

### Requirement: Playback derives from committed state

The editing session MUST invalidate generated CSD on commit, undo or redo. It MUST stop playback except for changes admitted by a verified live reconciliation contract. Compatible bound manual values and Mixer gate vectors qualify under that contract. Failed regeneration MUST disable fresh playback until recovery.

#### Scenario: Edit produces an invalid score

- **WHEN** regeneration fails after an edit
- **THEN** the session reports the failure and cannot play the previous snapshot

#### Scenario: Commit, undo or redo a compatible live control

- **WHEN** a changed manual value or gate vector is compatible with the current performance
- **THEN** history advances as usual and the active run reconciles the new committed state. Pending startup for an obsolete revision is still cancelled

### Requirement: Reversible score layer properties

Native and WASM documents SHALL accept named, revision-bound edits to layer name, color, mute, solo and supported height without changing unrelated content, order or identities. The desktop SHALL publish a changed edit through one history entry and invalidate stale playback. A linked Audio gate eligible for live reconciliation follows the Mixer gate contract.

#### Scenario: Mute and restore a mixed layer

- **WHEN** the composer changes event flags, saves, undoes and redoes
- **THEN** generated events follow mute and solo scope, clips retain their positions and saved state follows history

#### Scenario: Audio authority

- **WHEN** the mixer is active and a track uses Audio mode
- **THEN** the header changes its linked channel without touching stored event flags and refuses an unlinked change

#### Scenario: Stale or unsupported property

- **WHEN** the target revision is stale, a name is invalid or the requested height is unsupported
- **THEN** the document, pending work and redo state remain unchanged

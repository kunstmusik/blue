## ADDED Requirements

### Requirement: Freeze and Unfreeze Score objects

The desktop SHALL offer reversible single-placement Freeze and Unfreeze with owned media and a retained source.

#### Scenario: Freeze succeeds

- **WHEN** an eligible render finishes in the same project context
- **THEN** the original placement identity wraps the authored source and a new WAV

#### Scenario: Restore without media

- **WHEN** a user unfreezes a retained original with missing audio
- **THEN** history restores the authored source without requiring that audio

#### Scenario: Reject stale work

- **WHEN** a cancelled or stale render finishes
- **THEN** the completion cannot replace a placement or overwrite existing media

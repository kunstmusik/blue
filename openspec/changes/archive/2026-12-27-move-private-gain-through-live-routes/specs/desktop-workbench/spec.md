## MODIFIED Requirements

### Requirement: Confirm a private gain body during playback

The desktop MUST treat a confirmed qualified private gain UDO edit on Master Post or on a supported dynamically installed tap as one reversible Mixer change while retaining the healthy running pass.

#### Scenario: Stage, cancel and confirm

- **WHEN** the composer edits the UDO body in Edit Effect Definition
- **THEN** staging and Cancel leave the project and sound unchanged
- **AND** OK publishes one change and Undo and Redo follow the same effect identity

#### Scenario: Preserve the held voice

- **WHEN** a confirmed body changes the supported attenuation during one held voice
- **THEN** the same pass adopts the gain while preserving phase
- **AND** a refused edit leaves the last confirmed sound intact and permits a later valid change

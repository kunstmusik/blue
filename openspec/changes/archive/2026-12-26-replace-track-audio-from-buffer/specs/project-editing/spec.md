## ADDED Requirements

### Requirement: Replace selected Track audio from a single copy

The model SHALL validate the entire selection before replacing Track clips with independent copies and fresh identities in one undoable operation.

#### Scenario: Apply the captured command

- **WHEN** multiple Track audio targets receive one valid clip
- **THEN** each keeps its original slot and authored start, plain replacements keep target duration and excerpts keep donor duration, and undo restores exact keys and payloads

#### Scenario: Reject an incompatible target

- **WHEN** a selected SoundObject accompanies a Track AudioClip
- **THEN** audio replacement cannot replace only a subset and leaves the document and history intact

#### Scenario: Reject a destination whose authored duration changes meaning

- **WHEN** a plain donor would shorten a bounded destination because playback tempo differs from the project clock, or a target or result is empty or outside representable time
- **THEN** the entire submission fails and all existing keys, history and serialized data remain intact

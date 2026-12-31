## ADDED Requirements

### Requirement: Offer buffer replacement on compatible Track audio

The Track menu SHALL dispatch replacement against a captured same-document audio buffer and revision.

#### Scenario: Apply the captured command

- **WHEN** the clipboard changes after the menu opens
- **THEN** the stale command performs no edit and cannot consume a later clipboard

#### Scenario: Reject an incompatible target

- **WHEN** a selected SoundObject accompanies a Track AudioClip
- **THEN** audio replacement cannot replace only a subset and leaves the document and history intact

#### Scenario: Reject a foreign clipboard or stale inspector

- **WHEN** the copied audio belongs to another document or the inspected audio target changes before menu invocation
- **THEN** the desktop cannot submit the captured replacement

## ADDED Requirements

### Requirement: Preview and relink Track audio

The desktop SHALL show a time-aligned Track waveform and permit a verified replacement of the selected recording.

#### Scenario: Relink one source

- **WHEN** a replacement fits the selected clip and access scope
- **THEN** the project can save and undo the relink without changing neighboring clips

#### Scenario: Delayed reply

- **WHEN** the target changes before a read returns
- **THEN** the stale result cannot change the new selection or replace its preview

## ADDED Requirements

### Requirement: Private Machine playback in Clips

The managed Clips run SHALL keep separate private Audio Machine voices for eligible bins, including when display names match.

#### Scenario: Repetition and retirement

- **WHEN** two such loops sound together, one Track is stopped and the composer then stops all clips
- **THEN** both repeat their own sound, the second continues independently through the first Stop and both fall silent after Stop All

#### Scenario: Edit during playback

- **WHEN** a private bin changes while the original startup is active
- **THEN** refresh refuses that changed bin with a restart notice without replacing the active voice or blocking eligible sibling updates
- **AND** a fresh launch after retirement uses the current instrument body

#### Scenario: Managed input cannot claim a private number

- **WHEN** Blue Live or MIDI targets a private voice by number, fractional instance or numeric string during a Clips run
- **THEN** the queue rejects the entire batch before any note is admitted and still accepts installed Orchestra and Track targets

#### Scenario: Replace a private bin and edit a sibling

- **WHEN** a paste replaces a private bin with a new identity while a public sibling changes
- **THEN** only the sibling receives new events and undo restores the original private binding
- **AND** redo keeps the replacement pending until a fresh launch compiles its own body

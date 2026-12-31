## ADDED Requirements

### Requirement: Verify reviewed examples through desktop playback and render

Desktop compatibility checks SHALL distinguish generation, performed audio and rendered audio on an original project from those on its saved edited copy. Native audio checks MUST be opt-in, limited to individually reviewed digests and isolated from real devices and user projects.

#### Scenario: An original and an edited copy both perform

- **WHEN** the desktop check opens a reviewed example and later reopens its saved Master level edit
- **THEN** each version independently exhibits playback progress, Stop, replay and non-silent stereo null capture at the authored realtime rate
- **AND** both published WAVs carry measured stereo signal at the requested disk rate, with preserved duration and the expected gain change after the edit

#### Scenario: A case no longer matches review

- **WHEN** the input or manifest source digest differs from its pin, the exact package path is missing or duplicated, or the record contains a diagnostic or lacks either valid profile hash
- **THEN** the check rejects it before opening a project or starting any performer

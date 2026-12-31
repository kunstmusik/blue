## ADDED Requirements

### Requirement: Compact Global Score tempo in ordinary playback

For a single numeric Global Score tempo table with digit-leading fields starting at beat zero with no competing project map, Blue SHALL interpret a first beat adjacent to the lowercase t opcode like a separated first beat. Ordinary engine automation and transport SHALL use the same pass-relative tempo, preserving ordered steps and ramps. Saving and generating CSD SHALL retain the authored Global Score spelling.

#### Scenario: Play a compact table after reopening

- **WHEN** a composer reopens a project containing only `t0 132` in Global Score and plays an excerpt
- **THEN** the playhead advances 2.2 beats per second from the excerpt start, the project ruler remains independent and the generated score retains the compact statement

#### Scenario: Reject an unqualified clock before engine startup

- **WHEN** a compact statement has missing fields, literals starting with a sign or decimal point, decreasing beats, nonfinite numbers, nonpositive BPM or a competing clock
- **THEN** ordinary playback planning fails without publishing a partial plan or changing the saved project
- **AND** compact syntax alone does not authorize scheduled playback or suppression of a competing project map during CSD generation

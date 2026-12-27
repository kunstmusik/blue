## ADDED Requirements

### Requirement: Single source Send tap selection

The negotiated stereo routing companion SHALL sample a source's sole compiled Send before or after its fader according to the active site. The Send MUST contribute once with its original token, amount writer and gate. Ordinary CSD and saved project content MUST remain independent of live site storage.

#### Scenario: A source changes its tap

- **WHEN** the same single Send moves between Pre and Post on its original source
- **THEN** the live graph moves the token without changing the strip or allocating a new writer
- **AND** Undo and Redo restore the corresponding site and amount binding

#### Scenario: An entry has no eligible tap

- **WHEN** a replacement, cross-strip transfer or move between taps of a multi-Send source cannot use the original binding
- **THEN** the project retains the edit for replay without redirecting a compiled writer to a different entry

#### Scenario: A new sibling follows an unconfirmed move

- **WHEN** an originally single Send shares its source with a newly authored sibling
- **THEN** independent route updates keep the original token at its last confirmed tap regardless of intermediate projections
- **AND** removing the sibling permits the original Send to change taps again

## ADDED Requirements

### Requirement: Corrected Mixer placement projections

The portable model SHALL prove the placement order of a corrected effect and a dependent move before a grouped paste, retaining runtime identities and the original placement revisions without granting project edit or playback authority.

#### Scenario: Correct an unavailable middle paste in place

- **WHEN** a middle effect paste, cross-strip move immediately before that effect, nonempty grouped effect paste immediately before the mover and single Definition changing the first effect's code occur in consecutive observed publications
- **THEN** the first read-only projection shows the correction at the original paste revision with the mover at its original site
- **AND** the second shows the same corrected effect immediately after the mover at the move revision, with the group present only in the final authored document
- **AND** both retain the original surviving keys, bindings and order without changing authored XML, revision or history

#### Scenario: Reject unproven correction

- **WHEN** the correction changes only metadata, targets another entry, includes additional edits, crosses a publication gap or branch, or comes from replay
- **THEN** no correction projections are released, even for otherwise equivalent final placements

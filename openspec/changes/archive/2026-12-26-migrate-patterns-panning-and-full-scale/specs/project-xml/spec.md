## ADDED Requirements

### Requirement: Historical Score containers and project settings

The raw project migrator SHALL wrap direct pre-2.3 Pattern rows in order, retain inactive Csound text and move validated historical Score panning to its current Mixer owner.

#### Scenario: Competing layer sequences

- **WHEN** direct beta rows and a populated wrapper coexist
- **THEN** fail with a conflict instead of merging ambiguous sequences.

#### Scenario: Mixed panning ownership

- **WHEN** both locations carry different valid values for one field
- **THEN** retain the Mixer value with a warning and migrate missing fields, keeping an omitted Mixer disabled.

#### Scenario: Commented full scale

- **WHEN** an old global orchestra contains only a commented assignment
- **THEN** preserve the comment without enabling either profile.

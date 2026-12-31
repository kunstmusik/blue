## ADDED Requirements

### Requirement: Edit piano roll field definitions

The document SHALL expose ordered field definitions and apply typed changes atomically while retaining note keys, templates and unrelated values.

#### Scenario: Change a field with existing notes

- **WHEN** the composer adds, updates, moves or removes a definition
- **THEN** each note keeps the values associated with its surviving fields and new fields use their defaults
- **AND** undo restores the original definition order, note value order and removed values

#### Scenario: Protect authored values and references

- **WHEN** a change would cause a duplicate, break a template reference or silently change an existing value
- **THEN** it fails without affecting history, playback or the project

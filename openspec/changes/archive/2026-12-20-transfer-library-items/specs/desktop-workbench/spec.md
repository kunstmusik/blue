## ADDED Requirements

### Requirement: Transferring library items

The desktop SHALL provide contextual project and user library transfer commands and compatible drag destinations with guarded publication.

#### Scenario: Choose a destination

- **WHEN** a library item is pasted or dropped on a supported destination
- **THEN** the matching editor receives an independent item or an explicitly linked Instance through one undoable project operation

#### Scenario: Cancel or reject

- **WHEN** a destination is ineligible, changes during the action or the composer cancels
- **THEN** no original is lost and no partial edit is published

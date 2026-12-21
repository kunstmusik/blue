## ADDED Requirements

### Requirement: Tracker keyboard note entry

Blue SHALL provide focused Tracker note entry, octave adjustment, navigation and shortcut controls using Electron behavior.

#### Scenario: Keyboard notes

- **WHEN** a note key is mapped in an eligible column
- **THEN** the editor writes the expected value with the selected octave

#### Scenario: Input isolation

- **WHEN** an ordinary text field has focus
- **THEN** grid commands do not consume its text

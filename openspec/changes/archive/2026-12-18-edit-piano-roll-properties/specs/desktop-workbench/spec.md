## ADDED Requirements

### Requirement: Edit the selected roll's core settings

The score object editor SHALL offer Notes and Properties tabs for a placed roll. The Properties form SHALL show its scale name and support Instrument ID, Note Template, Base Frequency, Frequency/PCH/MIDI and Transposition in Electron order.

#### Scenario: Edit, save and return to notes

- **WHEN** the user enters a valid value and presses Enter, leaves the field or saves
- **THEN** the editor commits the changed value once and refreshes the project and generated CSD
- **AND** switching tabs preserves the roll's selection, scrollable controls remain reachable in a compact dock, and pitch mode changes update note geometry

#### Scenario: Guard the draft and its target

- **WHEN** the user cancels a draft, attempts to publish invalid input or triggers a delayed callback after a target change
- **THEN** the editor cannot publish the invalid or stale input or apply it to another object
- **AND** typing in a field does not run note shortcuts or create history entries for individual keystrokes

## ADDED Requirements

### Requirement: Direct layer creation from the Score

The Score SHALL offer a double-click target beneath each editable top-level group to append a layer in that group.

#### Scenario: Append in place

- **WHEN** a composer double-clicks the spacer below one editable group
- **THEN** one new layer appears in that group and a single Undo restores the original layout

#### Scenario: Edit a chain

- **WHEN** a composer activates a note processor control
- **THEN** the editor targets the requested layer or group without adding a layer

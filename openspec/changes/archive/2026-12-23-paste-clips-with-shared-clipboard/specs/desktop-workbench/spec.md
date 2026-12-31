## MODIFIED Requirements

### Requirement: Clip transfers in the workbench

The Clips panel SHALL support clip transfers through project-scoped controls. Transfer eligible library SoundObjects and root Track placements to bins through drag and the shared clipboard, move or copy bins, and place clips and finite scene passes back at an explicit Score beat. Reject placement conflicts before publication.

#### Scenario: Apply clip transfers

- **WHEN** a composer drops or pastes a supported item, or confirms a previewed Score placement
- **THEN** the independent destination survives save and undo removes the complete transfer

#### Scenario: Reject stale clip transfers actions

- **WHEN** a scene pass collides with authored material or the target changes
- **THEN** no partial placement or displaced material is published

### Requirement: Copy Live Space material to Clips

Blue SHALL allow a supported Blue Live object to be copied or cut and pasted into a Clips slot through the shared clipboard.

#### Scenario: Scene transfer

- **WHEN** a user copies a Live Space object and pastes on a slot
- **THEN** an independent one-shot clip is added and the Live Space object stays intact

#### Scenario: Stale selection

- **WHEN** the project or slot has changed since Paste was offered
- **THEN** the paste cannot overwrite the new contents

## ADDED Requirements

### Requirement: Clips on the shared clipboard

A copied or cut clip SHALL paste into another Clips slot, the Score and Blue Live wherever the target can hold its content, as one undoable step.

#### Scenario: Paste a clip into the Score

- **WHEN** a user copies a clip and pastes on a Score layer
- **THEN** one pass of its content appears at the paste position and one undo removes it

#### Scenario: Audio clip and Blue Live

- **WHEN** a user copies an audio clip and opens the menu of a Blue Live cell
- **THEN** Paste is not offered

#### Scenario: Place a scene

- **WHEN** a user chooses Place in Score on a scene
- **THEN** the placement preview opens

### Requirement: Clips edits rely on Undo

Blue SHALL replace an occupied slot and delete a scene without a confirmation and restore the earlier content with one undo.

#### Scenario: Occupied slot

- **WHEN** a user drops, moves or pastes a clip onto an occupied slot
- **THEN** the slot is replaced at once and one undo restores it

#### Scenario: Delete a scene

- **WHEN** a user deletes a scene that holds clips
- **THEN** it disappears at once and one undo restores the scene and its clips

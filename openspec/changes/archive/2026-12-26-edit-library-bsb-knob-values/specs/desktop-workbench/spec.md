## ADDED Requirements

### Requirement: Detached library instrument knob gestures

The Library Item Editor SHALL display a saved BlueSynthBuilder instrument's Interface alongside its text and private opcode tabs. A supported manually bound knob SHALL use the shared project control geometry and keep its reversible edits local to its item. Unsupported controls SHALL remain read-only.

#### Scenario: Edit a nested value with the pointer or keyboard

- **WHEN** a composer adjusts a supported knob in a nested group and accepts the gesture
- **THEN** the instrument draft reflects the value and one local undo restores the previous value
- **AND** project history, active audio, other drafts and the stored library item remain unchanged until an explicit action for that owner

#### Scenario: The active interface changes during a drag

- **WHEN** focus, zoom, host frame or item changes before release or the composer presses Escape
- **THEN** the preview is cancelled and a late release cannot commit to the old or new item

#### Scenario: Return to saved state

- **WHEN** Revert successfully reloads a knob draft
- **THEN** the Interface reflects its stored value and discards the obsolete local undo and redo entries

## ADDED Requirements

### Requirement: Keyboard access to color and line choices

The desktop SHALL provide named, visibly focusable actions for preset colors and selectable inactive LineObject and ZakLineObject rows.

#### Scenario: Traverse and choose a preset

- **WHEN** the user tabs between color presets
- **THEN** focus identifies the preset by its hex value without changing the project
- **AND** Enter or Space activates the same choice as a click exactly once

#### Scenario: Inspect another line

- **WHEN** the user tabs to a selectable line and activates it with Enter or Space
- **THEN** the editor exposes that line's fields without editing the project
- **AND** focus movement alone leaves the selection and drafts intact

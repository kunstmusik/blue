## ADDED Requirements

### Requirement: Edit fields and overrides in Notes

The desktop SHALL show the selected field, note values and the single-note Override control in the piano roll.

#### Scenario: Adjust values by dragging

- **WHEN** the composer drags a pin or uses a modified vertical drag on a note
- **THEN** the grid and lane share selection and one release applies the visible clamped values in a single history step
- **AND** cancellation, navigation and stale callbacks cannot write a different note

#### Scenario: Override one template

- **WHEN** the composer selects exactly one note and enables Override
- **THEN** valid committed text replaces that note's template and unchecking restores inheritance
- **AND** Escape abandons pending text and saving commits it to the captured note

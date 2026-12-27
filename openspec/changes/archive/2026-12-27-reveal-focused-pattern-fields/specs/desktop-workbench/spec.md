## ADDED Requirements

### Requirement: Reveal keyboard focus in the Pattern editor

When the shared Pattern editor overflows its dock, Blue SHALL reveal the newly focused input without editing the document or changing split preferences.

#### Scenario: Move between the score and upper editor

- **WHEN** a composer navigates to the row score by keyboard in a short dock and returns to the upper editor
- **THEN** the active input is visible after each move
- **AND** the selected cell and authored data stay unchanged

#### Scenario: Keep manual control

- **WHEN** the composer scrolls the viewport without changing focus
- **THEN** ordinary redraws do not undo that scroll

#### Scenario: Navigate in a narrow detached frame

- **WHEN** keyboard navigation reaches an offscreen field in a horizontally scrolled editor
- **THEN** the visible area includes that field, or its caret on any axis where the field cannot fit
- **AND** changing focus leaves the other axis alone when its target is already in view

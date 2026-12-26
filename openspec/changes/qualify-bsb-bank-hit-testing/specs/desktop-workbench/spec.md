## ADDED Requirements

### Requirement: Qualify BSB slider-bank hit regions and recall

The BSB editor SHALL resolve slider-bank input to the visible member across zoom, native font substitution and preset recall.

#### Scenario: Bank edges

- **WHEN** a scaled nested bank is scrolled and its last visible member is pressed
- **THEN** the painted member receives input and padding cannot trigger another control

#### Scenario: Recall after cancellation

- **WHEN** zoom cancels a drag before a different preset is recalled
- **THEN** the preview is gone and recall updates the intended members with one undoable edit

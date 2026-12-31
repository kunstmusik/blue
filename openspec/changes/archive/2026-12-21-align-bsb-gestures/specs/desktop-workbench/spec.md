## ADDED Requirements

### Requirement: BSB designer and performance gestures

Blue SHALL allow a live design preview to extend the canvas without losing its drag or changing the document early.

#### Scenario: Expand preview

- **WHEN** a designer drags beyond the committed edge
- **THEN** the preview is visible and a release publishes one edit while Escape restores the original extent

#### Scenario: Stale gesture

- **WHEN** the owner or projection changes during a gesture
- **THEN** a late reply cannot publish against the new state

#### Scenario: Focused axis

- **WHEN** a keyboard gesture targets one axis
- **THEN** its supported keys affect only the intended value

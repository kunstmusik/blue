## ADDED Requirements

### Requirement: Author Track audio clips

The desktop SHALL create and edit authorized audio on a Track through reversible gestures.

#### Scenario: Release a drag

- **WHEN** a valid preview ends in the same Score
- **THEN** a single operation changes only the selected clip

#### Scenario: Cancel or invalidate a drag

- **WHEN** the user cancels or the placement becomes stale
- **THEN** the preview disappears without changing history

#### Scenario: Trim under an envelope

- **WHEN** the shorter duration cannot accommodate both fades
- **THEN** the edit is rejected without truncating either fade

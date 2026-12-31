## ADDED Requirements

### Requirement: Project panning controls

The document SHALL preserve and edit panning enablement, the project pan law and boost, and each strip’s mode, position, width and two independent side positions through reversible typed operations.

#### Scenario: Mode changes preserve stored controls

- **WHEN** a user edits width, switches to Dual Pan, crosses the two sides, disables panning and later restores Stereo Pan
- **THEN** the shared position and original width return, untouched fields and automation survive, and undo and redo preserve all parameter IDs

#### Scenario: Reject incompatible input

- **WHEN** a request supplies an unknown mode or law, a nonfinite or out-of-range fraction, or a manual value for an automated field
- **THEN** the entire edit fails without changing the project or its history

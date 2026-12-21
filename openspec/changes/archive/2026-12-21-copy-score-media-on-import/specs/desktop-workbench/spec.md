## ADDED Requirements

### Requirement: Import media into a saved Score project

Blue SHALL respect the saved project's copy preference for Score Track media selection and record the resulting project-relative path.

#### Scenario: Existing destination

- **WHEN** a different file occupies the intended path
- **THEN** import preserves existing content and selects a distinct name

#### Scenario: History

- **WHEN** the user undoes and redoes an imported recording
- **THEN** the media stays available for replay

#### Scenario: Failure

- **WHEN** preparation fails
- **THEN** the project and unrelated files remain unchanged

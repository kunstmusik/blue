## ADDED Requirements

### Requirement: Select the destination for captured code

Blue SHALL open a dedicated editable name, group and code form for a selection, and save one snippet through the existing revision-checked profile.

#### Scenario: Capture

- **WHEN** a composer selects code and invokes Add to Code Repository
- **THEN** the exact selection seeds the form and its editor remains unchanged

#### Scenario: Stale destination

- **WHEN** the saved repository changes before publication
- **THEN** the draft remains available and group identity must be confirmed before reusing a non-root destination

#### Scenario: Close

- **WHEN** a project close would destroy an active form
- **THEN** the owner keeps the draft until the form is resolved

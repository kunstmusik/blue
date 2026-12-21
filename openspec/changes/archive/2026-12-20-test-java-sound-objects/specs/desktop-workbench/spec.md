## ADDED Requirements

### Requirement: Java placement test preview

Blue SHALL use current draft source and On Load settings without editing the project or starting audio.

#### Scenario: Pending draft

- **WHEN** the selected script has an uncommitted valid change
- **THEN** Test uses the change without publishing it to project history

#### Scenario: Late response

- **WHEN** the test target is no longer current
- **THEN** no preview appears for the new selection

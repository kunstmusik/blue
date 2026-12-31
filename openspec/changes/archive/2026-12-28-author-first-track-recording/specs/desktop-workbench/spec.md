## ADDED Requirements

### Requirement: First Track recording in a saved project

The desktop SHALL offer explicit session folder consent when Add AudioClip is invoked on an eligible Track in a saved editable project without local audio access, even before the project has any audio references.

#### Scenario: Pending startup checks

- **WHEN** recovery or abandoned-file review is still pending
- **THEN** first import leaves those prompts and their picker ownership intact and the composer can retry after startup

#### Scenario: Continue the original placement

- **WHEN** the composer grants a valid folder and the same placement is still current
- **THEN** Blue continues to the recording picker at the requested Track and beat with existing import and history rules

#### Scenario: Copy or link

- **WHEN** Copy Imported Media is enabled
- **THEN** the session grant for this first import requires the saved project’s directory and an incorrect choice leaves the request retryable
- **AND** with copying disabled the composer can authorize the recording directory instead

#### Scenario: Declined or stale access

- **WHEN** folder consent is declined, selection fails or the captured project or placement becomes stale before approval
- **THEN** Blue grants no access, makes no clip or file and releases the pending request

#### Scenario: Continue composing after reopen

- **WHEN** the Welcome composition includes an assigned automation curve and a project-relative Track recording and is saved, edited, undone to clean and reopened
- **THEN** the same notes, pattern, timing maps, assignment, curve and recording range survive and the new session needs its own audio authorization

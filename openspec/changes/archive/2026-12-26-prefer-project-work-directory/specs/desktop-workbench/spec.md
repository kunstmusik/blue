## ADDED Requirements

### Requirement: Preferred folder for project dialogs

Project dialogs SHALL honor an optional preferred work directory as a fallback behind their more specific locations. The setting SHALL NOT authorize media or project execution.

#### Scenario: Open and Save As

- **WHEN** an applied directory exists and no session or project location takes priority
- **THEN** project Open and untitled Save As start there

#### Scenario: Existing location

- **WHEN** the project has a source directory or a trusted recovery suggestion
- **THEN** its Save As location takes priority over the preference

#### Scenario: Settings draft

- **WHEN** the user cancels a change, enters a relative path or removes the directory
- **THEN** the previous preference remains on cancellation or validation failure, and an unavailable folder falls back safely

## ADDED Requirements

### Requirement: Workbench project files

The workbench SHALL start with an editable untitled project. New and Open for Editing MUST create independent windows. File menus and shortcuts SHALL support Save and Save As. First Save and Save As MUST publish only to unused filenames and retarget only on success. Picker cancellation, stale responses, close and quit MUST protect unsaved work. Java settings SHALL remain scoped to the original project.

#### Scenario: First save

- **WHEN** a composer edits the untitled score, invokes Save and picks an unused name without an extension
- **THEN** the workbench creates a canonical .blue file, displays its name and keeps undo and redo across the new savepoint

#### Scenario: Existing project

- **WHEN** a composer explicitly opens a project for editing and saves
- **THEN** the desktop applies the existing conflict checks to that file and keeps the original window's edits independent

#### Scenario: Save As with a competing writer

- **WHEN** a destination already exists or another writer creates it during staging
- **THEN** the other file survives, local changes remain available and the current project keeps its previous path and checkpoint

#### Scenario: Cancelled or stale picker

- **WHEN** a save picker is cancelled or returns after the user changes the draft
- **THEN** no file is written and the current draft remains available

#### Scenario: New location for a trusted project

- **WHEN** Save As succeeds for a project opened with Java enabled
- **THEN** the old playback is stopped, the new project directory is used and Java is disabled

#### Scenario: Close with another unsaved window

- **WHEN** a composer requests Quit from another workbench
- **THEN** pending or unsaved project changes require confirmation before their window closes

## ADDED Requirements

### Requirement: Score Manager and score creation

The desktop SHALL expose Score Manager and direct creation of PianoRoll, PatternObject and PolyObject in eligible score locations.

#### Scenario: Author from scratch

- **WHEN** a composer opens New Project and creates an eligible layer and an object
- **THEN** the score can select the new object and open its existing editor or nested layers

#### Scenario: Cancel a removal

- **WHEN** the composer dismisses a confirmation
- **THEN** the current document and selection remain intact

## MODIFIED Requirements

### Requirement: Workbench project files

With no file, Blue SHALL show New Project, Open a .blue Project and any recent files. A successful choice opens in place. New and Open from a workbench MUST create independent windows. File menus and shortcuts SHALL support Save and Save As. First Save and Save As MUST use unused paths and retarget only on success. Cancellation, stale pickers, close and quit MUST protect edits. Java settings SHALL remain scoped to the original project.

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

#### Scenario: Startup without a document

- **WHEN** the composer starts Blue without a file
- **THEN** the welcome screen shows the Blue title, description and two actions beneath an inactive transport and hides the recent section if the list is empty
- **AND** New Project starts an editable untitled project with an empty arrangement, one blank Track and no path or authored music
- **AND** launching with an explicit file bypasses the welcome screen and preserves the requested mode

#### Scenario: Choose a project

- **WHEN** the composer chooses Open or selects a recent file
- **THEN** a valid .blue project opens for editing without starting audio or inheriting permission to execute Java
- **AND** cancellation or failure leaves the welcome screen available, with an explanation on failure
- **AND** closing or replacing the welcome screen prevents late picker responses from opening a document

#### Scenario: Remember and forget recent projects

- **WHEN** the composer opens or saves an editable project and restarts the application
- **THEN** the ten most recent distinct project paths appear newest first, with filename and path
- **AND** failed operations, read-only previews, source files and untitled projects never add entries
- **AND** removing a recent entry persists across restarts without opening or deleting the file

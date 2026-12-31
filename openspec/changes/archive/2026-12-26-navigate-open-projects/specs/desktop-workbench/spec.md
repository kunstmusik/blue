## MODIFIED Requirements

### Requirement: Workbench project files

With no file, Blue SHALL show New Project, Open a .blue Project and any recent files. The first new editable project opens in place from Welcome. New and Open from a workbench MUST create independent windows for new projects. File menus and shortcuts SHALL support Save and Save As. First Save and Save As MUST use unused paths and retarget only on success. Cancellation, stale pickers, close and quit MUST protect edits. Java settings SHALL remain scoped to the original project.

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

### Requirement: File menu Recent Projects submenu

The application File menu SHALL include a `Recent Projects` submenu after `Render to Disk and Open` that stays synchronized with `RecentProjects` across concurrent windows, disambiguates duplicate names, opens valid selections, and provides `Clear Recent`.

#### Scenario: Empty recent list

- **WHEN** no recent projects are recorded
- **THEN** `File → Recent Projects` contains only a disabled `No Recent Projects` item

#### Scenario: Populated list and disambiguated labels

- **WHEN** recent projects exist including duplicate basenames or distinct native spellings of the same directory
- **THEN** `File → Recent Projects` lists up to 10 entries in most-recent-first order using single-line disambiguated labels, followed by a separator and `Clear Recent`

#### Scenario: Opening a valid or stale recent project

- **WHEN** a user selects a recent project from `File → Recent Projects`
- **THEN** an already open project receives focus, a new valid editable project replaces `Welcome` in place or opens a new `Workbench` window and moves to the top, while a stale or invalid project shows an alert without opening a broken window or altering the list

#### Scenario: Clearing recent projects and persistence failure

- **WHEN** a user invokes `Clear Recent`
- **THEN** the list clears, persists as empty, and updates open `Welcome` windows and `File → Recent Projects` back to `No Recent Projects`; if persistence fails, the previous confirmed list is restored and an error alert is shown

#### Scenario: Concurrent menu synchronization

- **WHEN** another window records, forgets, or clears a recent project
- **THEN** both the application menu `Recent Projects` submenu and the non-macOS `File` dropdown reflect the updated list without disturbing `PlaybackChecks`

### Requirement: Dropping files into a project

The workbench SHALL accept one file dragged from the File Manager or the operating system on a compatible target and apply it as one undoable edit. A refused, cancelled or stale drop MUST leave the project and its media folder unchanged. A drop MUST NOT authorize execution.

#### Scenario: Audio on a Track

- **WHEN** one supported audio file is dropped on a Track layer
- **THEN** a clip starts at the snapped beat with the duration of the file, and the import preference decides whether the media is copied

#### Scenario: Audio on a Clips bin

- **WHEN** one supported audio file is dropped on a bin
- **THEN** the bin holds an audio clip and one undo removes it

#### Scenario: Several files or an unsupported file

- **WHEN** more than one file, a folder or an unsupported format is dropped
- **THEN** a message explains the refusal and nothing changes

#### Scenario: Target changes during import

- **WHEN** the project or target changes before the import finishes
- **THEN** no clip is inserted and a newly copied file is removed

#### Scenario: Blue XML file

- **WHEN** an instrument, UDO, sound object or effect file is dropped on its matching list
- **THEN** a detached copy is inserted, and a file with other content is refused

#### Scenario: Project file

- **WHEN** a `.blue` file is dropped on the workbench
- **THEN** Blue focuses the existing owner of that file or opens a new window without any script or audio grant and leaves current edits untouched

## ADDED Requirements

### Requirement: Multiple project navigation

Blue SHALL accept multiple project selections from Welcome and File Open, resolve aliases by file identity, and expose Previous Project and Next Project for live project owners.

#### Scenario: Another copy

- **WHEN** the composer selects a file already open for editing
- **THEN** ordinary Open focuses its owner and Open Another Copy instead permits an independent edit from disk with the usual conflict checks and no inherited grants

#### Scenario: Recovery alias

- **WHEN** an ordinary project selection or drop resolves to a .blue~ file
- **THEN** reject it before normal activation and direct the composer to select the recovery file itself

#### Scenario: Mixed selection

- **WHEN** a selection includes valid projects, an invalid file and a recovery copy
- **THEN** each selection receives its own result, recovery decisions and errors are presented in sequence, and a failed file does not prevent later opens

#### Scenario: Consecutive startup questions

- **WHEN** several selected projects require recovery or local audio permission
- **THEN** await each window and its startup decisions before advancing and release the wait if the opened owner closes
- **AND** a conflicting Open or Quit cannot replace an unanswered warning

#### Scenario: Redirected project alias

- **WHEN** a .blue symlink points elsewhere after opening
- **THEN** the first editor retains the original checked target for recovery and Save, and opening the new target resolves independently

#### Scenario: Project cycling

- **WHEN** a composer cycles in either direction among projects with floating frames
- **THEN** focus wraps through the main project windows only without replacing documents or changing drafts

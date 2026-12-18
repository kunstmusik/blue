# Desktop Workbench Specification

## Purpose

Use the [GPUI application](../../../apps/blue-gpui/README.md) as the desktop client of Rust BlueData and the existing Blue Engine. See [desktop assets and BSB parity evidence](evidence.md) for the supported text behavior and limits.

## Requirements

### Requirement: Editor and layout

The workbench MUST retain text and undo state across dock layout resets. Tree-sitter issues SHALL be advisory, with inspection paused above the supported size.

#### Scenario: Layout reset

- **WHEN** a user rearranges tabs, edits the CSD and resets the layout
- **THEN** the edited CSD remains available and the user can undo the change

### Requirement: Project and raw CSD sources

The workbench SHALL distinguish the editable CSD buffer from a read-only projection of a project. It MUST show load and generation failures, suppress unavailable playback and leave project execution capabilities disabled by default. With explicit Java opt-in, only deliberate playback SHALL request Java execution on a committed snapshot.

#### Scenario: Open a project

- **WHEN** a supported project is opened without edit mode
- **THEN** the user can inspect its generated CSD and warnings without enabling writes or starting audio

#### Scenario: Unsupported input

- **WHEN** the reader rejects a project
- **THEN** the user sees its diagnostic and no invented score or fallback playback

#### Scenario: Standalone orchestra or score

- **WHEN** a user opens a standalone source file outside a Blue project or CSD
- **THEN** only that source opens in the editor and both the playback button and shortcut leave the engine stopped

#### Scenario: Trusted playback

- **WHEN** a user enables Java for the open project and selects Play
- **THEN** generation runs off the UI thread and only a current successful result may start the engine

#### Scenario: Cancel a pending generation

- **WHEN** playback stops, a project mutation commits or the window closes while Java generation is pending
- **THEN** the host cancels the operation and discards any late result without starting audio

### Requirement: Owned engine process

Playback MUST require an explicit command. The desktop host SHALL own the child process, temporary snapshot and bounded diagnostic output and clean up on termination.

#### Scenario: CSD snapshot

- **WHEN** the editable buffer changes during playback
- **THEN** the current run retains its original snapshot and the next run uses the new text

#### Scenario: Engine missing

- **WHEN** the user requests playback without an available engine
- **THEN** a recoverable failure leaves the editor usable

### Requirement: Proportional and authored fonts

The desktop SHALL register Blue's bundled Roboto fonts before the first window and retain separate monospace text for code and engine output. Registration failures MUST leave the workbench usable with a diagnostic. Application typography MUST preserve authored Blue Synth Builder family, size and style.

#### Scenario: Machine without user-installed Roboto

- **WHEN** the workbench initializes its text system
- **THEN** bundled Roboto is available to the proportional theme and the four regular, bold, italic and bold italic variants can be selected independently

#### Scenario: Unusual label size

- **WHEN** an existing project includes a BSB font below the UI text size minimum
- **THEN** opening and saving retain the original value regardless of the active theme

### Requirement: macOS bundle identity

The local macOS application bundle SHALL declare the existing Blue icon and carry its bundled fonts' copyright and license.

#### Scenario: Build the app bundle

- **WHEN** the developer runs the macOS staging script
- **THEN** the declared icon resolves to the Blue ICNS in Resources and the font notice and license are present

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

### Requirement: Project transport and playback position

The desktop SHALL expose play, stop, rewind, marker navigation, loop and follow for editable projects. It MUST distinguish the project clock from process lifetime and keep the controls usable through app zoom.

#### Scenario: Audition a range

- **WHEN** a user plays a committed passage
- **THEN** the toolbar shows position in beats and time and identifies the selected interval
- **AND** the root playhead follows reported Csound progress from the render start through project tempo changes, with optional horizontal follow

#### Scenario: Navigate the score

- **WHEN** a user selects a previous or next marker or rewinds
- **THEN** the render start moves to the corresponding cue or score boundary and rewind clears the range end
- **AND** toggling Follow alone leaves project history unchanged

#### Scenario: Loop and stop

- **WHEN** a looped performance finishes successfully with positive audio progress
- **THEN** the player repeats the same generated snapshot until stopped, invalidated or failed
- **AND** stopping during generation or performance prevents any late restart

#### Scenario: Missing progress

- **WHEN** the engine supplies no progress or fails
- **THEN** the desktop does not invent elapsed audio or start a retry loop and the outcome remains inspectable

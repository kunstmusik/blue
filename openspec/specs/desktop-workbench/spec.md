# Desktop Workbench Specification

## Purpose

Use the [GPUI application](../../../apps/blue-gpui/README.md) as the desktop client of Rust BlueData and the existing Blue Engine. The [Csound progress protocol](../../../native/blue-engine/README.md#environment-variables) defines the playback clock. See [desktop assets and BSB parity evidence](evidence.md) for the supported text behavior and limits.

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
- **AND** New Project starts one editable, playable untitled starter with no path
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

### Requirement: Electron transport layout

The desktop playbar SHALL follow Electron’s geometry, icons, typography, theme and states. It SHALL put playback on the left, center separate Playhead and Selection cards across the window and reserve the right for live controls. Unavailable capabilities SHALL be identified as unavailable. File, editing, view and dock commands SHALL stay accessible outside the playbar.

#### Scenario: Default project at standard width

- **WHEN** a project opens at 1200 logical pixels wide at 100% zoom
- **THEN** the two 192-pixel time cards have a 12-pixel gap centered on the window midpoint
- **AND** the playback buttons use the shared blue palette, a filled stop glyph, an F for Follow and the repeat icon for Loop
- **AND** no project title, draft, history, save, panel or zoom command shifts the group

#### Scenario: Reading a range in project time

- **WHEN** the render interval runs from beat 1 to beat 3 at 60 BPM with the default ruler formats
- **THEN** Playhead shows `1.00` and `0:01.000` and Selection shows `1.00`, `3.00` and `2.00`
- **AND** clearing the interval restores three dashes
- **AND** the playhead follows the primary and secondary project formats and Selection follows the primary format

#### Scenario: Seeing the range on the score

- **WHEN** the user selects a passage on the root time bar
- **THEN** the ruler shows green and yellow endpoints with a translucent green interval
- **AND** the time cards preview the current interval during a drag and revert on cancellation
- **AND** an orange playhead follows playback

#### Scenario: Resizing and zooming

- **WHEN** the effective width drops below Electron's single-row threshold
- **THEN** the cards move above the controls where space permits and playback stays accessible without covering the dock content
- **AND** the current time and selection details remain available at 300% zoom in a 480×510 window
- **AND** displaced project, panel and view actions remain available through menus or shortcuts

### Requirement: Project time rulers

The root score SHALL show the primary project time ruler and show a second row exactly when enabled. Both SHALL position major and minor marks according to the project time display, tempo, meter, sample rate and timecode settings. The two rows, object edges and pointer hit targets SHALL share a bounded beat axis, independent of app zoom.

#### Scenario: Read the same cue in two units

- **WHEN** a project opens at default magnification in 4/4 at 60 BPM with BBT above TIME
- **THEN** two 20-pixel rows at 100% zoom show measure 1 at beat zero, `1|2` at beat one and measure 2 at beat four, aligned with `0:00`, `0:01` and `0:04`
- **AND** the first four beats occupy 400 logical pixels for a short default score

#### Scenario: Select on the primary ruler

- **WHEN** the user selects beats 1 through 3 on the primary ruler
- **THEN** the primary row and score show the range and the second row stays clear
- **AND** a click on the second row leaves the range and history untouched
- **AND** one undo restores the original range

#### Scenario: Navigate local and unusual coordinates

- **WHEN** the user changes application or local magnification, views a nested score, or opens an unusually long project
- **THEN** ticks remain finite and bounded, local beats stay local, and navigation does not edit the saved project
- **AND** a disabled secondary ruler occupies no space

### Requirement: Independent desktop project sessions

A composer SHALL retain the same session across layout changes. File publication MUST preserve accepted edits and the previous saved checkpoint on failure.

#### Scenario: Competing write

- **WHEN** applying an edit during Save succeeds but another writer changed the file
- **THEN** playback is invalidated, the new edit remains undoable and dirty, and the other file is intact

#### Scenario: Independent panel identity

- **WHEN** a user reorders the tabs or rebuilds the layout and selects another score
- **THEN** the actual score editor opens for that target with all unrelated buffers intact

### Requirement: Responsive workbench updates

The workbench MUST publish recent-list mutations without waiting for the file lock or a disk flush on the UI thread. The writer SHALL preserve the order of accepted changes, merge other writers under the lock and finish pending work on normal shutdown. A failed recent update MUST leave project saves independent. Rendering SHALL consume prepared output and respect focus, zoom, window ownership and active menu state.

#### Scenario: Rapid changes under lock contention

- **WHEN** several successful opens or saves occur while the recent-list lock is busy
- **THEN** the in-memory order updates immediately and the background writer handles contention without delaying the UI

#### Scenario: Repeated frames and window transitions

- **WHEN** output is unchanged during playback or focus transfers to another window
- **THEN** rendering can reuse the previous output and a detached view cannot overwrite the active menu state

### Requirement: Score layer headers

Headers SHALL present the layer name, color, M and S in Electron order. The timeline SHALL share authored row heights with the headers, keep controls aligned at app zoom and let the user rename, recolor and resize supported layers. Unsupported automation and processor controls MAY be omitted.

#### Scenario: Height preview

- **WHEN** the composer drags a resizable layer edge
- **THEN** its header and content resize together and a valid release commits once while interruption restores the previous height

#### Scenario: Color and name

- **WHEN** a composer edits a layer name and color
- **THEN** existing phrase colors remain intact and a new phrase inherits the new color

### Requirement: Multi-phrase score interaction

The score SHALL render selected phrases in the Electron style, support Shift toggles and marquee selection, and offer group movement and clipboard actions without stealing text input shortcuts.

#### Scenario: Add and move

- **WHEN** the composer adds a second phrase to a selection and drags either selected body
- **THEN** both preview with a common offset and a valid release publishes one operation

#### Scenario: Interrupted gesture

- **WHEN** a selection gesture is cancelled or becomes stale
- **THEN** transient geometry is discarded without committing changes to the document

### Requirement: Score object inspector

The desktop SHALL present the properties of a supported single placement in the right dock in Electron field order. It SHALL support inspection and nested navigation for placed PolyObjects and reject stale field commits.

#### Scenario: Inspect and open a group

- **WHEN** a composer clicks a placed PolyObject and then double-clicks it
- **THEN** its properties can be inspected and the group opens to its own child layers

#### Scenario: History and navigation

- **WHEN** the composer changes an accepted property, navigates or traverses history
- **THEN** the inspector follows the current target without applying a previous target’s draft

### Requirement: PatternObject in the score editor

The desktop SHALL show the selected placed PatternObject in the existing Score Object Editor with the reference grid, row controls, score preview and common object properties. It SHALL protect pending project text and invalidate stale playback on a committed pattern edit.

#### Scenario: Select and paint

- **WHEN** a composer selects a pattern and clicks or paints its grid
- **THEN** the beat ruler, row headers and step display stay aligned and one accepted gesture creates one undoable edit

#### Scenario: Cancel a stroke

- **WHEN** a composer presses Escape, releases outside, changes focus or loses the original viewport or binding before release
- **THEN** the preview clears without applying to this or a later selection

### Requirement: Pattern row text fields

The desktop SHALL edit row names and multiline scores inside the docked pattern editor. It SHALL bind field drafts to the active row, preserve pending input across unrelated events and publish accepted changes through project history.

#### Scenario: Finish a field

- **WHEN** the user saves, confirms a name, changes row or leaves a valid field
- **THEN** the completed field is committed once, the view displays the resulting value and outdated playback stops

#### Scenario: Cancel text or receive a stale event

- **WHEN** the user cancels with Escape or the old field sends a delayed completion
- **THEN** no unintended edit reaches the old or new row

### Requirement: Pattern row and timing controls

The desktop SHALL place row controls below the name and mute column and editable beat and subdivision counts above the grid. It SHALL route accepted edits through project history and preserve selection by position during a row mutation.

#### Scenario: Move similar rows

- **WHEN** two rows have matching names and the selected row moves
- **THEN** selection follows the moved row without comparing its label, including through undo and redo

#### Scenario: Empty pattern

- **WHEN** the last row is removed
- **THEN** the grid allows adding a new row and never displays an editable buffer belonging to the removed row

#### Scenario: Set grid timing

- **WHEN** a user edits the displayed counts and commits a valid value
- **THEN** the grid, step count, history and playback state reflect the accepted edit and a cancelled or invalid value has no lasting effect

### Requirement: Piano roll note movement in the score editor

The desktop SHALL display the selected placed piano roll using its own note dimensions, tuning and snap settings and let the user move one existing note using a transient preview.

#### Scenario: Move a note in the active pane

- **WHEN** a user drags a note across beats and scale degrees and releases over the grid
- **THEN** the editor uses the displayed grid and the authored offset and publishes at most one history entry
- **AND** a committed move invalidates playback and supports undo, redo and saving

#### Scenario: Cancel a note preview

- **WHEN** a drag loses its current document, revision, selection, geometry, pane or focus, or the user presses Escape or releases outside the grid
- **THEN** the preview is discarded without applying a move or consuming redo

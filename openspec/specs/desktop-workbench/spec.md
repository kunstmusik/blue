# Desktop Workbench Specification

## Purpose

Use the [GPUI application](../../../apps/blue/README.md) as the desktop client of Rust BlueData and the existing Blue Engine. The [Csound progress protocol](../../../native/blue-engine/README.md#environment-variables) defines the playback clock. See [desktop assets and BSB parity evidence](evidence.md) for the supported text behavior and limits.

## Requirements

### Requirement: Editor and layout

The workbench MUST retain text and undo state across dock layout resets. Tree-sitter issues SHALL be advisory, with inspection paused above the supported size.

#### Scenario: Layout reset

- **WHEN** a user rearranges tabs, edits the CSD and resets the layout
- **THEN** the edited CSD remains available and the user can undo the change

### Requirement: Project and raw CSD sources

The workbench SHALL distinguish the editable CSD buffer from a read-only projection of a project. It MUST show load and generation failures, suppress unavailable playback and leave project execution capabilities disabled by default. Java MUST require an explicit project grant. Only Play may run a committed project. Python Test MAY evaluate only the selected source in a fresh helper.

#### Scenario: No implicit script execution

- **WHEN** a project is opened or an assignment is selected or edited
- **THEN** neither project scripts nor an instrument preview run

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

With no file, Blue SHALL show New Project, Open a .blue Project and any recent files. New SHALL replace Welcome or open a fresh window from a workbench. Open SHALL follow the identity and destination checks. File menus and shortcuts SHALL support Save and Save As. First Save and Save As MUST use unused paths and retarget only on success. Cancellation, stale pickers, close and quit MUST protect edits. Java settings SHALL remain scoped to the original project.

#### Scenario: First save

- **WHEN** a composer edits the untitled score, invokes Save and picks an unused name without an extension
- **THEN** the workbench creates a canonical .blue file, displays its name and keeps undo and redo across the new savepoint

#### Scenario: Existing project

- **WHEN** a composer explicitly opens a project for editing and saves
- **THEN** the desktop applies the existing conflict checks to that file and keeps any other project window's edits independent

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

- **WHEN** the composer chooses an unowned file from Welcome using Open or a recent entry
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
- **THEN** the 192-pixel Playhead and 256-pixel Selection cards have a 12-pixel gap and the pair is centered on the window midpoint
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
- **THEN** playback continues, the new edit remains undoable and dirty, and the other file is intact

#### Scenario: Independent panel identity

- **WHEN** a user reorders the tabs or rebuilds the layout and selects another score
- **THEN** the actual score editor opens for that target with all unrelated buffers intact

#### Scenario: Save during playback

- **WHEN** a user saves a project, for the first time or under another name, while it plays or Play is being prepared
- **THEN** playback continues with the folder it was compiled for, and the next Play uses the new folder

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

#### Scenario: Rename a Sound group from its heading

- **WHEN** a composer views visible Sound group headings, including unnamed or identically named groups
- **THEN** show the authored name alone or a readable fallback in muted text on a dark heading with ordinary Score canvas opposite
- **AND** double-clicking the editable label reveals that exact group's name field in Score Manager, even after scrolling
- **AND** Escape cancels while Enter accepts a valid change as one undoable rename

#### Scenario: Reach the correct group processors

- **WHEN** a Sound or Pattern group heading is visible
- **THEN** place its independent N beside the name and keep the button reachable with long names at app zoom
- **AND** preserve Track behavior and never use a root group as a nested editing target
- **AND** when a lone default Sound group heading is hidden, keep its group processor command in Root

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

The desktop SHALL show the selected placed PatternObject in the existing Score Object Editor with the reference grid, row controls, score preview and common object properties. It SHALL protect pending project text and keep a running pass playing when a pattern edit commits.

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
- **THEN** the completed field is committed once, the view displays the resulting value and playback continues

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
- **AND** a committed move supports undo, redo and saving, and invalidates playback unless a verified scheduled session explicitly admits the move

#### Scenario: Cancel a note preview

- **WHEN** a drag loses its current document, revision, selection, geometry, pane or focus, or the user presses Escape or releases outside the grid
- **THEN** the preview is discarded without applying a move or consuming redo

#### Scenario: Distinguish an applied move from a requested move

- **WHEN** a scheduled move is pending, accepted for processing, confirmed applied, rejected or no longer confirmable
- **THEN** the desktop identifies the last confirmed revision separately from the requested edit, reports any failure or uncertainty and offers recovery without a second transport

### Requirement: Piano roll note edge targeting

The desktop SHALL offer a horizontal resize cursor and gesture on either end of the topmost existing note in the visible editable piano roll. The body SHALL retain its time and pitch move gesture. Hover and press SHALL agree at all app zoom levels.

#### Scenario: Keep a short note movable

- **WHEN** the pointer is inside the note's full hit width, with a minimum width of four logical pixels at 100% zoom
- **THEN** distances strictly below the lesser of five logical pixels and one third of that width select the corresponding edge
- **AND** the middle and the exact thresholds select the body, including on a four-pixel note

#### Scenario: Overlap and clipping

- **WHEN** notes overlap or a viewport cuts through a note
- **THEN** the last authored hit wins and edge distances use its original bounds so the cut cannot create a new edge
- **AND** the ruler, pitch labels, scrollbars, masked areas and space below the last pitch cannot start or accept a resize

#### Scenario: Resolve a pitch boundary once

- **WHEN** the pointer lies exactly between two pitch rows
- **THEN** only the row beginning at that boundary can claim it, keeping the desktop's half-open rows where Electron includes both boundaries

### Requirement: Piano roll note resize gesture

The desktop SHALL let an unmodified primary drag adjust one edge in roll-local time while keeping the opposite edge and pitch fixed. It SHALL preview the result with the existing selection styling, enforce a minimum duration of five unzoomed pixels at the roll's horizontal scale and apply the roll's snap when enabled.

#### Scenario: Trim either side with beat snap

- **WHEN** the roll uses 64 pixels per beat and a one-beat grid, and a note spans beats 0 through 4
- **THEN** dragging its right edge left by 48 logical pixels at 100% keeps the end at 4 and dragging it left by 64 sets the end to 3
- **AND** dragging the left edge of that three-beat note right by 32 logical pixels rounds its start to 1, while dragging close to beat 3 backs the start off to 2
- **AND** the same beat displacements at other app zoom levels produce the same timing

#### Scenario: Resize without snap

- **WHEN** snapping is off and a user drags horizontally from inside an edge zone
- **THEN** the edge follows the pointer displacement from the press without jumping to the pointer or changing pitch
- **AND** the left edge stops at zero or the minimum duration, the right edge preserves even a signed start, and a left drag with no feasible nonnegative start leaves the note unchanged

#### Scenario: Protect a note at zero and avoid rounding-only edits

- **WHEN** a left drag at 64 pixels per beat with beat snap starts from (0.005, 0.073125) and moves right one pixel
- **THEN** the result is (0, 0.078125), preventing Electron's floating-point step back before beat zero
- **AND** the same one-pixel gesture from (1, 0.4) preserves the exact original pair and redo because the start snaps back to 1

#### Scenario: Keep a preview visible over another note

- **WHEN** a dragged note overlaps a sibling or extends the former time range
- **THEN** the desktop keeps the preview in front and the scroll geometry fixed until commit so the user can follow the dragged edge
- **AND** the committed view resumes authored paint order and updates its time extent, whereas Electron uses authored order and can grow the extent during preview

#### Scenario: Publish the final timing once

- **WHEN** a user releases a changed resize in the visible grid with the same editable target and gesture still valid
- **THEN** the release uses the final pointer position even if the last preview was elsewhere, keeps the note selected and publishes one undoable resize that invalidates stale playback
- **AND** selection, preview, a click, vertical-only motion and returning to the original horizontal position have no durable effect, safeguarding off-grid notes that Electron can snap on motion

#### Scenario: Discard a superseded resize

- **WHEN** the user cancels, releases outside the grid, loses capture, focus or activation, starts a competing command, or the pane, geometry, selection, document or revision becomes invalid
- **THEN** the editor discards the preview and any stale submission without applying a resize or consuming redo
- **AND** a late release cannot edit a subsequently selected note or placement
- **AND** where Electron can settle its last preview on release or a history command, the desktop requires a valid final position and uninterrupted ownership to avoid a hidden commit

### Requirement: Enter and remove notes in a placed piano roll

The desktop SHALL use Shift and the primary button in empty visible grid space to preview a note and append it once on valid release. Delete and Backspace SHALL act on the focused roll's selected note without deleting the score placement.

#### Scenario: Draw on the local beat grid

- **WHEN** the user Shift-presses on 8.00 at local beat 5.28 with beat snap, drags one beat right and releases
- **THEN** a gray note previews first at beat 5 for one beat, then for two beats, remaining on 8.00 regardless of vertical motion
- **AND** only release changes the document, with one history step, preserving the prior selection
- **AND** a Shift-click on a note cannot create a duplicate

#### Scenario: Enter without snap and cancel

- **WHEN** the roll has snap disabled
- **THEN** the press uses its unsnapped position and the initial and minimum duration equal five unzoomed pixels
- **AND** Escape, lost ownership, another command, an invalid release or a change of target or geometry discards the candidate and any stale submission without consuming redo

#### Scenario: Remove only the intended note

- **WHEN** Delete or Backspace acts in the focused editable roll
- **THEN** it removes the selected note in one undoable operation and clears its selection
- **AND** a surviving selection follows its identity through changes of sibling indices, undo and redo
- **AND** empty selection, read-only mode, pending drafts or stale input cannot remove notes or the parent placement

### Requirement: Select and edit multiple notes in a placed roll

The focused Notes editor SHALL select groups via Shift-click, an empty-space drag or Select All. Moving, resizing and deleting the selection SHALL each publish at most one undoable edit to that roll.

#### Scenario: Build and clear the selection

- **WHEN** a user drags a rectangle from empty space and releases in the visible grid
- **THEN** the selection includes the notes intersecting the rectangle in either drag direction
- **AND** Shift-click toggles individual notes, an unmodified empty click clears the selection, and Cmd or Ctrl plus A includes offscreen notes
- **AND** these actions leave playback and history unchanged

#### Scenario: Move and trim as a group

- **WHEN** a composer drags the body or either edge of a selected note
- **THEN** all selected notes preview a shared displacement with group pitch limits, local snap and minimum drag lengths, keeping each opposite edge fixed for a trim
- **AND** a valid release applies the final values once while keeping the selection
- **AND** pressing an unselected note replaces the selection and Shift-drawing in empty space still enters a single note

#### Scenario: Cancel and delete safely

- **WHEN** the editor loses ownership or the selection, geometry or target changes before a command completes
- **THEN** it discards stale group previews and requests without consuming redo
- **AND** Delete or Backspace in the focused roll removes only the selected notes and clears their selection without deleting the placement

### Requirement: Local piano note clipboard and context menu

The focused Notes surface SHALL offer Copy, Cut, Paste, Remove and Select All through its context menu and local keyboard commands. Its clipboard SHALL survive changing placements within one project window independently of text and score clipboards.

#### Scenario: Copy and reuse selected notes

- **WHEN** a composer copies selected notes with Cmd or Ctrl plus C and pastes with Cmd or Ctrl plus V
- **THEN** the phrase is appended once at the most recent grid press or at beat zero and pitch 8.00 if unset
- **AND** Cmd or Ctrl plus a click in empty space pastes there, and right-click sets the target without changing the selection
- **AND** copy leaves project state alone and successful paste commits one edit while keeping any surviving selected notes

#### Scenario: Cut and reject stale commands

- **WHEN** a composer uses Cut or Cmd or Ctrl plus X on a valid selection
- **THEN** removal and clipboard publication succeed together and one undo restores the original notes
- **AND** dismissal, loss of ownership, stale or read-only edits and failed commands leave history, playback and clipboard intact
- **AND** text focus, other project windows and the score retain their own clipboard handling

### Requirement: Edit the selected roll's core settings

The score object editor SHALL offer Notes and Properties tabs for a placed roll. The Properties form SHALL show its scale name and support Instrument ID, Note Template, Base Frequency, Frequency/PCH/MIDI and Transposition in Electron order.

#### Scenario: Edit, save and return to notes

- **WHEN** the user enters a valid value and presses Enter, leaves the field or saves
- **THEN** the editor commits the changed value once and refreshes the project and generated CSD
- **AND** switching tabs preserves the roll's selection, scrollable controls remain reachable in a compact dock, and pitch mode changes update note geometry

#### Scenario: Guard the draft and its target

- **WHEN** the user cancels a draft, attempts to publish invalid input or triggers a delayed callback after a target change
- **THEN** the editor cannot publish the invalid or stale input or apply it to another object
- **AND** typing in a field does not run note shortcuts or create history entries for individual keystrokes

### Requirement: Choose a scale in piano roll properties

The desktop SHALL offer a Scala file chooser beside the scale name and restore 12TET by right-clicking the name.

#### Scenario: Complete or abandon the picker

- **WHEN** the composer chooses a readable valid .scl file for the current placed roll
- **THEN** one history entry updates the scale name, base frequency, pitch grid and generated score
- **AND** cancellation, read errors, bad text and late replies cannot replace the tuning or target another roll
- **AND** the chooser releases Save before file I/O and notes with no row anywhere in the grid stay in the project outside the selection

#### Scenario: Reset while a draft exists

- **WHEN** the composer right-clicks the scale field
- **THEN** valid pending text is settled before reset and an invalid draft prevents the reset

### Requirement: Show Additional Fields in piano roll properties

The desktop SHALL provide the Electron-style table with editable name, type, minimum, maximum and default, a remove control and Add Field.

#### Scenario: Edit a definition in a compact dock

- **WHEN** the composer scrolls to Additional Fields and edits a cell
- **THEN** Enter or leaving a valid field applies the edit once and Escape discards uncommitted text
- **AND** invalid input stays correctable without changing the project or allowing a stale action on another roll

### Requirement: Edit fields and overrides in Notes

The desktop SHALL show the selected field, note values and the single-note Override control in the piano roll.

#### Scenario: Adjust values by dragging

- **WHEN** the composer drags a pin or uses a modified vertical drag on a note
- **THEN** the grid and lane share selection and one release applies the visible clamped values in a single history step
- **AND** cancellation, navigation and stale callbacks cannot write a different note

#### Scenario: Override one template

- **WHEN** the composer selects exactly one note and enables Override
- **THEN** valid committed text replaces that note's template and unchecking restores inheritance
- **AND** Escape abandons pending text and saving commits it to the captured note

### Requirement: Configure snap and the ruler in Notes

The desktop SHALL expose a snap toggle, step menu and ruler dialog and display the effective primary and optional secondary formats.

#### Scenario: Toggle snapping independently

- **WHEN** the composer presses the snap button or Alt+S in the roll and chooses a new step
- **THEN** note gestures and the grid use the new roll setting without changing score snap

#### Scenario: Apply or abandon the dialog

- **WHEN** the composer confirms a local ruler change
- **THEN** one history entry updates the visible rows
- **AND** cancellation, Escape or an obsolete dialog cannot change any roll

### Requirement: Preserve piano roll text in property and override drafts

The editor SHALL keep accepted whitespace in note templates, instrument IDs and existing field names through edit, paste, commit and cancellation.

#### Scenario: Change a trailing template argument

- **WHEN** a composer edits the end of a template containing a tab or line break
- **THEN** unchanged Csound tokens keep their original separators in the project and after save and reopen
- **AND** a pasted invalid name is rejected without committing a normalized replacement

### Requirement: Project scoped panel commands

Each workbench SHALL keep one live view per supported stable panel key. Window commands, shortcuts and programmatic reveals MUST select its tab, open its dock and recover a closed tab at the remembered position when available. Explicit focus commands MUST address only the target workbench and SHALL retain project drafts without creating layout history. Existing inline fields SHALL keep their blur semantics. A rejected field MUST remain available for correction or cancellation.

#### Scenario: Reopening a tab

- **WHEN** the user moves a tab, closes it and invokes its Window command twice
- **THEN** one copy occupies its previous group and index if possible, or its surviving region or default group, with the existing editor state

#### Scenario: Keyboard focus

- **WHEN** a project editor has focus, validation permits leaving and the user invokes a supported panel accelerator
- **THEN** the requested panel is visible and focused, other projects are unchanged and window close still follows the normal project guard

#### Scenario: Initial panels

- **WHEN** a new project workbench opens
- **THEN** Score is active and Orchestra is available on demand without placeholder commands for missing editors

### Requirement: Workbench edge docks and group zoom

The workbench SHALL support moving a live auxiliary tab or a group to the left, bottom and right including empty destinations, using pointer and explicit commands. It SHALL preserve tab order, active selection and independent dock sizes. The user MUST be able to minimize, reveal and pin panels without duplicating a view. Shift+Escape and the Kit zoom button SHALL maximize and restore the focused group, including tabs, independently of application and system zoom.

#### Scenario: Group move and recovery

- **WHEN** an auxiliary group moves to an empty edge, then a panel is minimized and pinned
- **THEN** each panel appears exactly once and closing the last tab leaves no orphan splitter

#### Scenario: Stale drag

- **WHEN** the source disappears or the user cancels a drag
- **THEN** the drop does not retarget another panel and no document history entry is created

#### Scenario: Group zoom

- **WHEN** a docked editor is maximized, the app is resized and the group is restored
- **THEN** the tab bar remains accessible and the previous layout returns within the available bounds

### Requirement: Native floating workbench frames

The desktop SHALL float and dock editor and auxiliary tabs individually and in groups using native GPUI windows. The project SHALL retain one session, selection, draft set, history and player. Each frame MUST own focus and local UI dispatch. Project actions SHALL remain scoped to their owner.

#### Scenario: Reveal a floating editor

- **WHEN** a window command requests a panel already floating in the same project
- **THEN** the owning frame selects and focuses the existing view without duplicating the tab or changing another project

#### Scenario: Partial return and lost origin

- **WHEN** one tab docks and the rest of its frame follows
- **THEN** surviving peers recover their order and active selection and an unavailable group falls back to a visible destination

#### Scenario: Veto and cleanup

- **WHEN** an open fails, an invalid edit prevents closure or a stale callback arrives
- **THEN** no live panel or unsaved draft is lost and no other target is affected
- **WHEN** the parent project actually closes or resets its layout
- **THEN** its floating windows retire with no orphaned views or new player

### Requirement: Recoverable workbench preferences

The desktop SHALL remember versioned panel layouts, floating frames, top-level window bounds and display state, and internal split locations independently of project files and undo history. It MUST validate stored state against available panels and displays and reuse live views. Reset Windows SHALL retire floating dock frames and restore default windows, splits, and layouts without discarding project buffers.

#### Scenario: Reopen an arranged workspace

- **WHEN** a compatible project window opens after a layout, window bounds, or split-location change and restart
- **THEN** dock order, splits, active tabs, sizes, minimized state, floating frames, return positions, window bounds/display state, and committed internal split sizes are restored without duplicate ownership

#### Scenario: Safe recovery

- **WHEN** the layout or window-layout file is damaged, a display disappears or a frame cannot reopen
- **THEN** Blue recovers a reachable layout and visible window bounds and keeps the document usable

#### Scenario: Durable reset

- **WHEN** a user resets windows with floating frames, resized splits, open secondary windows, and an unsaved project buffer
- **THEN** floating dock frames retire, persisted window bounds and split locations clear, open windows and live splitters reset to defaults, the buffer and its history survive, and a subsequent launch starts with default arrangements

### Requirement: Selected GenericInstrument editor

The desktop Orchestra SHALL display the arrangement beside the selected instrument and keep its editable body, global orchestra, global score and comments together with the existing project draft. It MUST expose embedded opcode text for inspection, retain other instrument classes and preserve draft safeguards when docked or floating.

#### Scenario: Edit multiple fields and return

- **WHEN** code, comments and global fields are changed across tabs and applied with score text
- **THEN** one history entry affects only the selected assignment and edited project fields, with the correct state after undo, redo and reopening

#### Scenario: Protect hidden fields

- **WHEN** the user cancels a switch or a prompt is superseded by further edits
- **THEN** hidden fields and selection stay intact and no history entry is created

#### Scenario: Narrow or zoomed editor

- **WHEN** the editor is resized, detached or zoomed
- **THEN** the selected editor and arrangement stay reachable and tab changes use the active frame

### Requirement: Arrangement authoring controls

The desktop SHALL offer creation, enabled state, name and ID editing, copy, paste and removal from Orchestra. It MUST preserve assignment identity across sorting, settle pending edits, protect unsupported dependencies and route changes through project history. The clipboard MUST retain a detached instrument copy independently of its source.

#### Scenario: Create and generate

- **WHEN** a GenericInstrument is created, named, assigned an ID and edited, saved and reopened
- **THEN** the assignment and code remain editable and the generated instrument is usable for project playback

#### Scenario: Copy, paste and remove

- **WHEN** the user copies an instrument, changes its source, pastes it into an available slot and removes the pasted assignment
- **THEN** the pasted data is independent and undo and redo restore the intended member, order, selection validity and dirty state

#### Scenario: Conflicting operation

- **WHEN** an ID is invalid or occupied, a target is stale, a draft conflicts or a dependency makes removal unsafe
- **THEN** the table retains the accepted state and the project remains recoverable without a partial edit

### Requirement: BlueSynthBuilder instrument workbench

Orchestra SHALL present BlueSynthBuilder assignments with an Interface, Code and UDO view, separate comments and a scrollable performance surface using authored positions and rendered control bounds.

#### Scenario: Change a nested knob

- **WHEN** a user adjusts a nested knob and releases it
- **THEN** one history step updates its binding and the next render reflects the value, while cancelling a preview leaves the original sound intact

#### Scenario: Inspect the authored layout

- **WHEN** a group, label or control is rendered in a constrained or zoomed pane
- **THEN** text and readouts contribute to derived bounds without rewriting stored widget dimensions

### Requirement: BlueSynthBuilder performance controls

The performance surface SHALL route each editable widget through typed project history using the measured control geometry and preserve authored dimensions across edits.

#### Scenario: Adjust a continuous or discrete value

- **WHEN** a performer changes a slider, bank member, XY pad, checkbox or menu choice
- **THEN** the correct stable widget changes with its resolution and automation restrictions, and a drag makes at most one undo step

#### Scenario: Enter text and paths

- **WHEN** a performer commits a text or file value
- **THEN** the stored change is reversible, and cancelling a draft or returning from a stale dialog cannot retarget a control

#### Scenario: Edit a curve

- **WHEN** a performer edits an unlocked line
- **THEN** valid points remain ordered and respect linked and pinned endpoints, while locked lines cannot change

### Requirement: BlueSynthBuilder design mode

The Orchestra interface SHALL offer a reversible designer for selected instruments while keeping design gestures separate from performance.

#### Scenario: Design a nested instrument

- **WHEN** the user enters a group and moves or resizes its child
- **THEN** the preview uses local coordinates, honors snapping and publishes at most one typed edit on release

#### Scenario: Set properties

- **WHEN** the user selects a control or edits grid settings
- **THEN** the inspector targets the current instrument and the document saves valid edits through history

#### Scenario: Cancel a design gesture

- **WHEN** the user cancels or a gesture loses its frame, geometry or target
- **THEN** the document stays unchanged and no performance gesture is delivered

### Requirement: BlueSynthBuilder design selection tools

The designer SHALL support multi-selection, clipboard actions, alignment, distribution, grouping and a font chooser.

#### Scenario: Align a selection

- **WHEN** the user selects multiple siblings and aligns or distributes them
- **THEN** the result uses the visible control bounds and produces a single history entry

#### Scenario: Change fonts

- **WHEN** the user picks a family, style and size
- **THEN** the designer previews the choice, applies on confirmation and preserves the original on cancel

### Requirement: Instrument preset manager

The interface SHALL expose the preset tree and authoring actions on the current BlueSynthBuilder instrument.

#### Scenario: Manage the selected preset

- **WHEN** the user opens the preset manager and selects a nested entry
- **THEN** commands target the selected item in the originating assignment and the tree reflects accepted history edits

#### Scenario: Avoid stale dialog commands

- **WHEN** a prompt is cancelled or loses its document or frame
- **THEN** no stale command is published

### Requirement: Mixer panel and insert selection

The workbench SHALL expose an editable project’s mixer through the Window menu and Shift+F5, using the real channel and insert order.

#### Scenario: Inspect mixer inserts

- **WHEN** the user reveals Mixer and selects either Gain in a channel
- **THEN** the selected slot, side of the fader and available commands identify that instance even after replay

#### Scenario: Protect pending state

- **WHEN** a menu or removal confirmation no longer belongs to the active revision and frame
- **THEN** the stale command makes no edit

### Requirement: Project effect windows

The Mixer SHALL open at most one native performance interface per project effect and publish its controls through revision-bound project history.

#### Scenario: Control same-name effects independently

- **WHEN** the user opens two Gain effects and changes one
- **THEN** the selected effect alone changes and reopening an existing interface focuses the original frame

#### Scenario: Handle missing targets

- **WHEN** the insert disappears or its project closes
- **THEN** the old window cannot publish changes to another effect and a restored entry can be reopened

### Requirement: Project effect definition dialog

The Mixer SHALL allow a staged definition edit for one project effect with a single history entry on acceptance, preserving other inserts and the local opcode list.

#### Scenario: Commit a full effect edit

- **WHEN** the user changes valid interface, code or definition fields and confirms
- **THEN** the selected insert alone changes and the complete edit can be undone or redone together

#### Scenario: Keep the original on cancellation or conflict

- **WHEN** a draft is cancelled or is no longer bound to the originating project, revision or frame
- **THEN** it cannot replace the project effect

### Requirement: Channel strip groups and gates

The Mixer SHALL keep Master fixed, group tracks by list in project order and expose linked group rename, extra render time, mute and eligible solo controls in the active frame.

#### Scenario: Repeated titles

- **WHEN** two nonempty track lists share a title and contain unnamed tracks
- **THEN** the groups remain distinct, numbering restarts per list and rename addresses only a uniquely associated list

#### Scenario: Explain effective mute

- **WHEN** solo excludes a dry output while a send remains audible
- **THEN** the strip distinguishes that state from authored mute and total exclusion. Master has no solo button

#### Scenario: Competing edits

- **WHEN** a numeric or group draft is cancelled, invalid, or loses its original project, revision or presentation
- **THEN** no partial edit is accepted and an unrelated pending edit remains recoverable

### Requirement: Tapered mixer faders

The Mixer SHALL support relative drag, accessible slider keys, double-click unity reset and exact numeric entry on source, Subchannel and Master strips. A completed change SHALL produce one history entry.

#### Scenario: Relative motion

- **WHEN** the user presses away from the cap, drags up and releases
- **THEN** the level starts from the authored value, moves along Electron’s cubic taper and commits once to the named strip

#### Scenario: Cancel or return to origin

- **WHEN** the pointer returns to its starting point or the gesture is cancelled by Escape, blur, lost capture, stale state, zoom or layout change
- **THEN** the original precision remains intact and neither history nor playback changes

#### Scenario: Alternative input

- **WHEN** the user operates the keys, resets the cap or enters a number
- **THEN** each accepted edit shows the resulting dB value and can be undone. Invalid text and abandoned composition cannot publish

### Requirement: Mixer pan presentation

The desktop SHALL expose the project’s panning settings and show the applicable signed pan or balance display and controls above each level section.

#### Scenario: Stereo and mono strips

- **WHEN** the user enables panning on a project with a confirmed mono clip track and stereo sources
- **THEN** the mono strip has one Pan control. Stereo strips offer Balance, Stereo Pan with position and width, and Dual Pan with separate left and right values

#### Scenario: Late media metadata

- **WHEN** the project, track inputs or relevant effects change while a layout request is outstanding
- **THEN** a late reply cannot reclassify a different strip, publish a gesture or revive a stale render

#### Scenario: One reversible movement

- **WHEN** a user changes a manual pan control with pointer or keyboard
- **THEN** the preview remains local until acceptance. Cancellation restores the original value, and disabling panning hides controls without losing data

### Requirement: Project effect construction and transfer

The mixer SHALL offer New Effect, Duplicate, Copy, Cut and Paste on eligible chains. The owning project’s clipboard SHALL contain a detached snapshot and survive changes of focus within that project.

#### Scenario: Create on an empty chain

- **WHEN** the user opens New Effect in Bus Pre, edits the interface and confirms
- **THEN** one complete instance is appended and selected in Bus Pre. Cancel and stale approval create no placeholder, history entry or window

#### Scenario: Transfer to another chain

- **WHEN** the user copies an effect and pastes repeatedly in another strip
- **THEN** Copy leaves history clean. Each paste follows the current selection or appends without one and selects the new copy. Another project cannot consume that private buffer

#### Scenario: Cut an open instance

- **WHEN** the user cuts an effect which has a pending performance edit
- **THEN** the existing draft policy prevents loss. Only a successful removal updates the clipboard and retires its window

### Requirement: Mixer output and Subchannel commands

The Mixer SHALL offer Add Subchannel, inline rename, removal and output selection. The UI and document SHALL agree about legal targets.

#### Scenario: Manage a bus

- **WHEN** a user adds a Subchannel, renames it by keyboard and removes it
- **THEN** the new strip has an available default name and routes to Master. Escape cancels a rename. Successful deletion returns focus to an adjacent Subchannel or the add control

#### Scenario: Failed or obsolete action

- **WHEN** a menu, name editor or removal prompt has an invalid route, competing draft, changed project, changed revision or different owning frame
- **THEN** the action cannot write a stale target or lose an unsaved field. The current destination remains identifiable even when missing

### Requirement: Mixer send authoring

The mixer SHALL present destination choices before insertion, display each send’s destination, and provide a destination and amount editor plus eligible per-entry commands.

#### Scenario: Choose a target

- **WHEN** the user chooses Add Send on an eligible Pre chain, then picks Bus
- **THEN** the chain gains one identifiable send to Bus. Cancelling the chooser adds nothing. Master cannot originate a send

#### Scenario: Adjust amount

- **WHEN** a send amount is dragged or adjusted with repeated keys
- **THEN** a completed gesture records one reversible edit and cancellation restores the exact starting value. Closing the editor preserves accepted edits

#### Scenario: Move a send

- **WHEN** the user invokes Move Send by menu or Alt+M
- **THEN** eligible strips and taps are offered, an accepted move selects the moved entry, and cancellation or feedback cannot detach the original

#### Scenario: Retarget or copy

- **WHEN** the user opens a send with an unresolved destination or a route that would cause feedback
- **THEN** the current value and unavailable choices are distinguishable and an eligible destination can be selected for repair. A stale editor cannot affect another entry

### Requirement: Run-scoped mixer observations

For an explicitly started metered project, the desktop SHALL receive real per-output RMS and sample peaks from the same engine performance as the playhead. Meter collection SHALL be bounded and independent of editor history.

#### Scenario: Read a measured signal

- **WHEN** an identified strip plays a known signal followed by silence through the supported engine
- **THEN** the host receives the expected active and silent values for the bound outputs. Progress and diagnostics continue independently

#### Scenario: Calibrate short peaks

- **WHEN** a one-window full-scale burst falls between playhead updates in a project with non-unit full scale
- **THEN** the measured peak reaches unity after normalization and survives coalescing. No progress timer is used as the signal source

#### Scenario: Reject an obsolete report

- **WHEN** the project, compiled binding set, pass or playback run changes, or a frame is corrupt or out of order
- **THEN** the report cannot modify the current values or a different project. A new pass can start at its own first sequence number

#### Scenario: Unavailable meter channel

- **WHEN** a supported unmetered path or a compatible older engine cannot provide readings
- **THEN** the desktop reports metering as unavailable when requested, presents no fabricated samples and preserves the underlying playback outcome

#### Scenario: Stop under pressure

- **WHEN** playback stops, fails, loops or is superseded while meter output is delayed or congested
- **THEN** the process and readers terminate according to the existing lifecycle, old readings clear, and meter congestion cannot block audio progress, a successful loop restart or the UI

### Requirement: Measured mixer displays

When enabled, each strip SHALL display its own measured RMS bars, sample peaks, numeric held peak, overload state and calibrated ruler. Transient readings and clearing SHALL leave the saved project and playback unchanged.

#### Scenario: Measure and clear

- **WHEN** a stereo strip receives different levels on the two sides including a full-scale peak and the user clears that strip
- **THEN** separate bars and the maximum held peak reflect the actual signal. Clear resets its peak and clip state, leaves neighboring strips intact and permits fresh samples

#### Scenario: Clear during a burst

- **WHEN** a full-scale burst is followed by silence between repaints and the composer clears the held reading
- **THEN** the burst was visible before clear, previously observed frames cannot relatch it, and a later overload on the same output is still detected

#### Scenario: Choose a scale

- **WHEN** the user selects a supported profile or changes window size, app zoom or dock presentation
- **THEN** ruler, bar, marker and overload indicators use the same scale and remain legible, with fader and routing controls reachable

#### Scenario: Idle or obsolete values

- **WHEN** metering is stopped, unavailable, disabled, or a new performance replaces the current run
- **THEN** the display distinguishes unavailable readings from a measured signal and never carries an old strip’s levels into the next run

### Requirement: Score layer automation target chooser

Eligible SoundObject and Track rows SHALL expose Automation (A) with their allowed target groups and current or other-row assignments. Choosing a target SHALL submit the validated assignment, move or removal for the row. The chooser SHALL expose Clear All for assigned references and Cleanup Missing for unresolved references eligible for cleanup. Its target groups SHALL reflect relevant arrangement and Mixer changes while Score remains open.

#### Scenario: Assign or move one named target

- **WHEN** a composer selects an available target or one owned by another eligible row
- **THEN** the target is assigned to this row and selected, the previous row no longer owns it, and the chooser distinguishes targets that share a caption
- **AND** choosing another row’s target preserves its enabled state and existing points, assigns the destination palette color and restores the original line on undo

#### Scenario: Inspect a linked Track

- **WHEN** a composer opens a Track's chooser
- **THEN** the chooser offers the Track's eligible owned instrument and any associated source channel, and Patterns rows offer no A control

#### Scenario: Dismiss an obsolete chooser

- **WHEN** the row, document or hosting window is replaced while the chooser is open
- **THEN** the pending command cannot act on another target and the chooser closes or reports the rejection in its current host

### Requirement: Selected automation line header

When the row has space and the selected reference resolves, its header SHALL show the line swatch, parameter name and access to its target path. Previous and next SHALL wrap around resolved assigned references, including when the saved selection is unresolved. Selecting a different line or changing its color SHALL use reversible project commands and survive save and reopen.

#### Scenario: Change the selected line

- **WHEN** a composer cycles past the last assigned line and changes the resulting line's color
- **THEN** the header shows the first line with its new color and undo and redo restore the corresponding header state

#### Scenario: Keep a compact row usable

- **WHEN** the row is shorter than the selected-line controls can fit
- **THEN** the A control stays available in the compact header

#### Scenario: Recover an unavailable selected line

- **WHEN** a tall row's saved parameter becomes unresolved while another assigned line remains eligible
- **THEN** the composer can cycle to the resolved line without reopening Score, and the saved selection changes only through the explicit command

### Requirement: Score automation display modes

The Score toolbar SHALL offer Score, Single Line and Multi Line modes. Score mode SHALL display passive lines and preserve object interactions. Single Line SHALL emphasize the selected resolved line and show its points. Multi Line SHALL show the resolved lines and their points. Lines SHALL follow shared row and beat geometry and remain aligned after scrolling, resize and zoom.

#### Scenario: Inspect a selected line

- **WHEN** a composer switches from Score to Single Line on a row with multiple lines
- **THEN** the selected line is emphasized and its points are shown, while the other lines remain visible without handles

#### Scenario: Draw a quantized or stepped line at a viewport edge

- **WHEN** a composer scrolls through a discontinuity or a selected point lies near the viewport edge
- **THEN** the visible segments follow the committed curve and the displayed handle still refers to its original point

#### Scenario: Read point values in a floating panel

- **WHEN** a composer hovers a selected line's point near the edge of a floating Score panel
- **THEN** its beat, value and applicable unit appear beside the point within that window and disappear when the point or panel is no longer active

### Requirement: Score placement input ownership

Placement shortcuts, object and background context commands, background creation, and placement drags SHALL be available only in Score mode.

#### Scenario: Suspend placement commands in a line mode

- **WHEN** a composer changes from Score to a line mode with a placement selected, including in a floating Score window
- **THEN** placement shortcuts and pointer actions leave the placement untouched, and returning to Score restores placement input against current targets

### Requirement: Graphical Single Line automation editing

Single Line mode SHALL edit only the selected eligible line. Pressing empty line space SHALL preview an insertion and allow an immediate drag. Horizontal motion SHALL obey score snap and captured neighbor boundaries. Right-click SHALL remove subsequent points while protecting the first. A Shift-drag span SHALL support a horizontal move, edge scale and Cmd/Ctrl-drag value adjustment. A completed edit SHALL publish at most one history entry.

#### Scenario: Insert and drag a point

- **WHEN** a composer presses empty line space and drags before release
- **THEN** the point and readout follow the pointer within the captured bounds and release records one addition at the final value

#### Scenario: Cancel a local draft

- **WHEN** a point or range gesture receives Escape or loses the captured target, focus, geometry or host
- **THEN** the view restores the committed curve, consumes gesture Escape before transport, and leaves history and playback preparation unchanged by the cancelled edit

### Requirement: Multi Line automation range gestures

Multi Line mode SHALL select a time span across the eligible rows intersected by a marquee, including eligible rows without automation lines. A plain marquee SHALL select automation only. Shift SHALL explicitly include intersecting SoundObjects and audio clips. Dragging within the marquee SHALL move it and dragging an edge SHALL scale it, with grid snap, Cmd/Ctrl bypass and viewport-edge autoscroll.

#### Scenario: Preview a joint move

- **WHEN** a composer Shift-selects a range and drags it
- **THEN** the affected curves and selected placement bars preview the same movement while excluded items stay in place, then one valid release commits the edit

#### Scenario: Cancel an obsolete marquee gesture

- **WHEN** the composer cancels, the score path or mode changes, or the captured target, focus, geometry or host becomes obsolete during a transform
- **THEN** the view shows the committed state, revokes pending autoscroll, consumes gesture Escape before transport, and creates no history entry

### Requirement: Project playback through an owned engine session

Play SHALL start supported editable projects with their committed Score and active parameter automation. The workbench MUST present capability, compilation and startup failures and release the session on Stop, completion, failure or close. A fallback MUST preserve the requested sound and transport.

#### Scenario: Perform an authored curve

- **WHEN** a user plays a project with an enabled supported gain curve
- **THEN** the first block uses the value at the selected start and subsequent output follows the curve without substituting a fixed value

#### Scenario: Follow and repeat a committed range

- **WHEN** a user plays a nonzero range containing a tempo change with Loop and Follow enabled
- **THEN** the beat and time readouts and playhead follow engine frames. Each cleanly completed pass with positive progress applies the same range and automation from its beginning, with fresh meter attribution

#### Scenario: Fail a pass with Csound errors

- **WHEN** Csound returns a terminal result and reports performance errors after making positive progress
- **THEN** the desktop reports failure and does not start another pass

#### Scenario: Preserve measured levels on the server

- **WHEN** a project with enabled meters has a short overload or two distinct Subchannels with colliding meter export names
- **THEN** readings use actual Csound full scale, retain the short peak under delivery pressure and stay attributed to the correct Subchannel. An unavailable equivalent stream uses a compatible fallback only if it preserves the requested sound, automation and meter behavior

#### Scenario: Reject stale startup or meters

- **WHEN** the user stops, closes, changes the startup revision or requests a new run while startup or an observation is outstanding
- **THEN** the retired result cannot start playback, move the display or populate Mixer meters for another run

#### Scenario: Recover from unavailable playback

- **WHEN** the engine fails startup or lacks capabilities needed for an authored curve
- **THEN** the desktop gives an actionable Output diagnostic, releases the failed session and permits explicit retry. The project remains editable and saveable

### Requirement: Compatible live manual controls

Editing a control SHALL NOT stop a healthy pass. Loss of trusted state SHALL retire the affected pass under the playback retirement requirement. Values bound to the running pass MUST act on the intended parameter. A completed gesture MUST use one project history entry. Preview, cancellation, failed delivery and readback MUST preserve canonical state and keep automation owners protected.

#### Scenario: Edit one bound control during Play

- **WHEN** a user adjusts a bound fader, pan control, Send amount or supported numeric instrument or effect control
- **THEN** the corresponding sounding value changes independently of other owners. Undo and redo reconcile the same binding while the run and edit remain compatible

#### Scenario: Respect owner update timing

- **WHEN** a numeric control of an enabled instrument or effect changes while a note is held
- **THEN** the value is written to the running pass, whatever code reads it. A control-rate reader changes at once. An init-rate reader keeps the held voice's value and takes the edit on the next note, without a notice

#### Scenario: Cancel a delivered preview

- **WHEN** a user cancels after a preview reached a sounding engine
- **THEN** the active binding returns to the committed value and no history entry is created. An unconfirmed restoration blocks competing writes and is shown as requiring recovery. A matching value alone cannot confirm restoration while an earlier preview might still apply

#### Scenario: Continue metering and repeat confirmed values

- **WHEN** a bound compatible value or gate changes through commit, undo or redo during metered loop playback
- **THEN** the same pass keeps its meter attribution. A verified repeat starts with the latest confirmed compatible state and fresh pass readings, leaving deferred values for the next Play

#### Scenario: Enforce ownership and expose delivery failure

- **WHEN** automation owns the target, the binding has retired or the engine declines a write
- **THEN** obsolete traffic cannot affect another run or owner. An automated value refuses a competing manual edit. An unapplied committed value stays in the project, a healthy pass continues and a notice shows the difference

#### Scenario: Value compiled into the pass

- **WHEN** a user edits a text, file or line control, or recalls a preset that changes one, during playback
- **THEN** playback continues, live values in the same edit are heard and a notice says that the rest is heard on the next Play

#### Scenario: Switch an effect or Send

- **WHEN** a user enables or bypasses an effect or a Send during playback with a mixer and a writer, including by undo or redo
- **THEN** held notes are heard with and without it at once, including one that was off when Play started

#### Scenario: An effect that is off does nothing

- **WHEN** Play starts with an effect that is off and the user never enables it
- **THEN** it initializes nothing: no file is opened, no command runs, no table is made and the output is unaffected

#### Scenario: An effect that is off cannot be compiled

- **WHEN** an effect that is off has code that would keep the pass from being compiled
- **THEN** Play starts without its code and enabling it is deferred with the notice

#### Scenario: An effect that is off cannot start

- **WHEN** a user enables an effect that was off at Play and it fails to initialize
- **THEN** playback and looping continue with the dry signal, a message says that it stays bypassed until the next Play and a completed pass is not reported as failed

#### Scenario: An effect that must not initialize twice

- **WHEN** an effect that is off uses a command, scheduling, evaluation, device or file-appending opcode listed in the design
- **THEN** enabling it during playback is deferred with the notice

#### Scenario: Toggle without a live path

- **WHEN** a user changes the mixer enable, a panning setting, an instrument enable or the mute or solo of a layer that is not an audio track
- **THEN** playback continues and a notice says that the change is heard on the next Play

#### Scenario: Deferred edit before a later one

- **WHEN** a deferred edit is followed by a value, mute, automation or note edit that the pass can take
- **THEN** the later edit is heard

#### Scenario: Engine is lost

- **WHEN** the engine crashes, disconnects or cannot confirm a write
- **THEN** playback ends with a notice and the project keeps the edit

### Requirement: Live mixer gate vector

The desktop SHALL publish a compatible Mixer mute or solo change as one effective gate vector. Confirmation MUST reflect the sounding run and preserve independent Score Event flags.

#### Scenario: Switch a linked gate

- **WHEN** the user changes a linked Audio header, solos a Subchannel or mutes Master during eligible playback
- **THEN** the Mixer and linked Audio views agree and the audible direct and send paths follow one confirmed gate state without editing Event flags

#### Scenario: Resolve a lost gate reply

- **WHEN** acknowledgement is lost after the engine may have adopted the vector
- **THEN** exact run-scoped readback confirms it or the change remains visibly unresolved. No delayed write can switch gates in a replacement performance

### Requirement: Reconcile committed automation while playing

The desktop SHALL apply compatible committed edits, undo and redo to the sounding automation as one verified update. It MUST preserve playhead and run identity and report rejected, uncertain or deferred delivery with a recovery action. An unconfirmed definition MUST NOT be presented as the audible result.

#### Scenario: Update a curve during a sounding note

- **WHEN** a point or a group of points changes on already installed compatible definitions, including undo and redo
- **THEN** the sounding values follow the accepted definitions on the current playback clock and according to the owner's verified update timing. Held notes keep sounding without a restart or playhead move

#### Scenario: Keep a batch together

- **WHEN** a multi-line edit cannot be applied atomically because a target, payload, budget or required operation is unsupported
- **THEN** no subset is deliberately sent. The committed edit remains available in history and explicit replay applies it in full

#### Scenario: Preserve authority during failure and replacement

- **WHEN** a write is uncertain, Stop or a newer run retires the binding, or a change of ownership is refused
- **THEN** obsolete replies cannot publish or unlock another run, and competing writes remain blocked for a target currently or possibly owned by automation. If delivery is ambiguous, explicit replay starts only after safe retirement of the old run

#### Scenario: Continue metering and repeat confirmed automation

- **WHEN** compatible automation-only commits, undo and redo occur during a metered loop, followed by a verified repeat
- **THEN** readings preserve attribution within the sounding pass. The next pass starts with fresh meter identity and the latest confirmed compatible definitions, leaving deferred edits for explicit replay

#### Scenario: Preserve ownership below the definition threshold

- **WHEN** an enabled curve yields fewer than two authored or projected points
- **THEN** the initial value remains automation-owned even without an installed definition. An edit crossing the definition threshold creates or deletes the definition on the running pass

#### Scenario: Cancel a lane gesture

- **WHEN** a draft drag is cancelled before commit
- **THEN** the audible definition, project revision and history remain unchanged

#### Scenario: Remove automation during playback

- **WHEN** a user removes, disables or undoes automation of a bound control while it sounds
- **THEN** the curve stops, the control's own value sounds and turning the control is heard without restarting

#### Scenario: Add automation during playback

- **WHEN** a user enables or assigns automation of a bound control, or undoes its removal
- **THEN** the curve takes over at the current playback position and the control is locked

### Requirement: Edit existing project UDOs from a dockable workspace

An editable project SHALL expose one on-demand UDOs panel through Window and Cmd/Ctrl+3, list its definitions in order and edit the selected definition's Code and Comments through project history.

#### Scenario: Select an overload

- **WHEN** the user selects the second of two same-name rows
- **THEN** the matching declaration, style, input form, body and comments are shown and the first definition is unchanged
- **AND** selecting another row after a valid edit publishes once and preserves the selected identity through undo and redo

#### Scenario: Protect unfinished edits

- **WHEN** a draft is composing, invalid, stale or in conflict with another owner
- **THEN** a command cannot publish it against a different definition or silently discard text or the redo branch
- **AND** cancellation leaves authored data unchanged

#### Scenario: Save from a detached frame

- **WHEN** the panel is floating and a user edits a definition and saves
- **THEN** only its owning project records the change, the saved file reopens with the edited text and the panel shortcut focuses that same frame

### Requirement: Project UDO list and signature commands

An editable project SHALL expose list and signature commands in UDOs and allow resizing the list without changing project history.

#### Scenario: Apply a complete draft

- **WHEN** a user changes a signature and body and applies
- **THEN** one project operation updates the selected overload and undo restores all fields

#### Scenario: Guard removal

- **WHEN** a removal request is cancelled or superseded
- **THEN** no other row or pending draft is removed

### Requirement: Style selection and UDO source preview

The UDO editor SHALL offer style conversion and a read-only Test Opcode source preview independent of project playback.

#### Scenario: Preview the selected overload

- **WHEN** a user opens Test Opcode on an edited definition
- **THEN** the dialog shows that declaration and body and closing it leaves the draft, project history and playback unchanged

### Requirement: Embedded Orchestra opcode workspace

Orchestra SHALL reuse the UDO editor for GenericInstrument and BlueSynthBuilder assignments while keeping pending changes bound to the original owner.

#### Scenario: Switch away from an unfinished UDO

- **WHEN** a composer selects a different assignment with a draft pending
- **THEN** the draft either commits on the original owner or remains recoverable without applying to the destination

### Requirement: Effect dialog UDO authoring

The definition dialog SHALL stage UDO edits on its own candidate and publish them only with an accepted effect.

#### Scenario: Cancel an edit

- **WHEN** a composer stages local changes and cancels
- **THEN** the project and history stay unchanged

#### Scenario: Confirm mixed edits

- **WHEN** the composer accepts an effect containing interface, text and UDO edits
- **THEN** one project command records all the changes and replay uses the edited caller

### Requirement: UDO transfers and completion

The workbench SHALL offer guarded UDO file and clipboard commands and scope completion to the current project and applicable local definitions. Completion SHALL distinguish callable UDOs by case-sensitive name, normalized input types and normalized output types. For an exact duplicate it SHALL retain the first visible definition in owner-local, project, then editor-buffer order. The local instrument or effect scope belongs only to that editor.

#### Scenario: Transfer a copy

- **WHEN** a composer copies and pastes a definition into another owner
- **THEN** editing the pasted copy does not change the source

#### Scenario: Change the active editor

- **WHEN** the composer switches owners with different signatures
- **THEN** completion follows the new owner and does not leak a stale local definition

#### Scenario: Cancel a file command

- **WHEN** a picker or a conflict is cancelled
- **THEN** the destination, project and pending drafts remain intact

#### Scenario: Equivalent declarations and distinct overloads

- **WHEN** local and project definitions have the same callable Classic and Modern signature but another definition has a different type list
- **THEN** completion shows the nearer equivalent definition once and retains the distinct overload without deleting either authored declaration

### Requirement: Score Manager and score creation

The desktop SHALL expose Score Manager and direct creation of PianoRoll, PatternObject and PolyObject in eligible score locations.

#### Scenario: Author from scratch

- **WHEN** a composer opens New Project and creates an eligible layer and an object
- **THEN** the score can select the new object and open its existing editor or nested layers

#### Scenario: Cancel a removal

- **WHEN** the composer dismisses a confirmation
- **THEN** the current document and selection remain intact

### Requirement: Shared user library persistence

The desktop SHALL use Electron’s Blue profile, SQLite schema and ordered migrations, including the one-time Java library migration and its state file.

#### Scenario: Share user content

- **WHEN** both hosts open the same profile and commit successive edits
- **THEN** the same item identities, revisions, payloads and root folders are visible after reopening

#### Scenario: Migrate once

- **WHEN** a legacy configuration is opened twice or two current hosts initialize concurrently
- **THEN** each eligible source is processed once and originals and unsupported payloads survive

#### Scenario: Refuse incompatible storage

- **WHEN** migration fails or the database uses an unknown newer version
- **THEN** the client reports failure and does not substitute an empty database or publish a partial schema

### Requirement: Browsing libraries and project SoundObjects

The desktop SHALL provide separate dockable Libraries and Project SoundObjects panels with scoped selection and read-only inspection.

#### Scenario: Find an item

- **WHEN** the composer opens Libraries and filters by type and text
- **THEN** the current user store shows matching entries or an explicit empty or failure state and selection can show the current item

#### Scenario: Inspect a shared definition

- **WHEN** the composer invokes Project SoundObjects from Window or F4
- **THEN** the panel lists the active project’s definitions independently from the user store and leaves history unchanged

#### Scenario: Ignore stale results

- **WHEN** the search, selection or project changes while a request is pending
- **THEN** an older reply cannot replace the current view or change either store

### Requirement: User library editing and organization

The desktop SHALL organize user libraries and edit detached instrument, UDO, effect and SoundObject items with explicit save and revert and revision-checked publication.

#### Scenario: Organize entries

- **WHEN** a composer creates, renames, duplicates or removes an eligible entry
- **THEN** the operation is validated by the shared repository, the tree refreshes and independent items remain independent

#### Scenario: Keep drafts distinct

- **WHEN** a composer edits an item and changes selection or closes its panel
- **THEN** the desktop keeps the unsaved work recoverable until saved or discarded explicitly

#### Scenario: Handle competing writers

- **WHEN** two windows edit the same saved revision
- **THEN** the later stale write cannot overwrite the earlier save and its draft stays available

### Requirement: Transferring library items

The desktop SHALL provide contextual project and user library transfer commands and compatible drag destinations with guarded publication.

#### Scenario: Choose a destination

- **WHEN** a library item is pasted or dropped on a supported destination
- **THEN** the matching editor receives an independent item or an explicitly linked Instance through one undoable project operation

#### Scenario: Cancel or reject

- **WHEN** a destination is ineligible, changes during the action or the composer cancels
- **THEN** no original is lost and no partial edit is published

### Requirement: Library exchange and recovery

The desktop SHALL import, export and recover user libraries compatibly with Electron while protecting originals, active clients and unsaved drafts.

#### Scenario: Review imports

- **WHEN** the composer selects an import with conflicts, duplicates or invalid entries
- **THEN** the composer can review the proposed changes before writing and cancellation preserves the existing library

#### Scenario: Export safely

- **WHEN** the composer requests export to a new or existing destination
- **THEN** the host uses the expected legacy filenames and preserves existing data on rejection or cancellation

#### Scenario: Recover storage

- **WHEN** opening or updating encounters a damaged store or stale revision
- **THEN** the UI exposes a safe explicit choice and protects the original and any unsaved draft

### Requirement: Orchestra BlueSynthBuilder authoring commands

Orchestra SHALL expose creation and guarded Generic conversion using the active project history.

#### Scenario: Settle before converting

- **WHEN** the user requests conversion with pending code
- **THEN** valid text is retained and an invalid or stale request leaves the original recoverable

#### Scenario: Show the result

- **WHEN** the user selects a newly created or converted builder
- **THEN** the existing builder editor opens and save and reopen retain the result

### Requirement: Orchestra row transfers and replacement

Orchestra SHALL offer guarded Cut, replacement and standalone .binstr import and export for supported instruments.

#### Scenario: Cut safely

- **WHEN** a cut is attempted
- **THEN** the clipboard changes only after successful project deletion and undo restores the original

#### Scenario: Round trip a file

- **WHEN** a composer exports and imports an eligible standalone instrument
- **THEN** the original stays intact and the new assignment is independent

#### Scenario: Cancel or reject

- **WHEN** a file operation is cancelled, malformed or stale
- **THEN** no pending draft, project or existing file is overwritten

### Requirement: BlueX7 instrument editor

Orchestra SHALL present the selected BlueX7 voice with operator and common controls, post-processing and a SysEx chooser.

#### Scenario: Review an import

- **WHEN** a composer chooses a supported single voice or bank
- **THEN** the requested voice is identified before applying it and cancellation leaves the instrument unchanged

#### Scenario: Protect delayed input

- **WHEN** the target changes during a review
- **THEN** the reply cannot change another assignment

### Requirement: Script instrument workspace

Orchestra SHALL keep Python and JavaScript instrument editing available independently of execution hosts.

#### Scenario: Open source

- **WHEN** a composer selects either script type
- **THEN** its source, UDO and global code are available without script execution

#### Scenario: Request a Python test

- **WHEN** a composer requests a test
- **THEN** only explicitly authorized execution may return generated text and stale responses cannot replace a newer editor

### Requirement: Project code panes

The workbench SHALL expose project Tables, Global Orchestra and Global Score as on-demand editors with separate shortcuts.

#### Scenario: Reveal code

- **WHEN** a user invokes a code shortcut or menu entry
- **THEN** the project’s single owning pane is opened or focused

#### Scenario: Protect a draft

- **WHEN** the user saves, undoes or moves a code editor
- **THEN** pending text is handled through the project draft contract without silent loss

### Requirement: Project Properties editor

The workbench SHALL open Project Properties in the owning project with access to project metadata, realtime, disk, media and Clojure settings.

#### Scenario: Reveal properties

- **WHEN** a user requests Project Properties
- **THEN** the editor is focused independently of Score Object Properties and other projects

#### Scenario: Invalid input

- **WHEN** a setting fails validation
- **THEN** its draft remains available without partial publication

#### Scenario: Read and edit long fields

- **WHEN** inactive Notes or realtime or disk Advanced Settings contain more lines than fit in a wide or narrow layout
- **THEN** the first line is visible at the top, long lines wrap and excess content stays inside the field
- **AND** entering edit mode retains the full value

#### Scenario: Compare metadata fields

- **WHEN** a project displays single-line Title and Author in wide or narrow layouts
- **THEN** the fields share the same height, insets and text baseline in read-only and editable states, including while editing Author

### Requirement: Score timing controls

The Score SHALL expose tempo and meter editing and project committed map changes to the ruler and transport.

#### Scenario: Edit maps

- **WHEN** a composer changes a point or meter entry
- **THEN** the confirmed edit appears in the corresponding view and undo restores the previous projection

#### Scenario: Preview a tempo change

- **WHEN** the user cancels a numeric edit or pointer preview
- **THEN** the existing timing map is retained

### Requirement: Clip grid authoring in the workbench

The Clips panel SHALL support clip grid authoring through project-scoped controls. Create, update, reorder, duplicate and delete scenes. Edit launch defaults, toggle empty and Stop cells and create, rename, recolor, duplicate and clear clips. Edit GenericScore text. Preserve authored IDs on moves and undo, allocate fresh IDs for copies and validate occupancy before replacement.

#### Scenario: Apply clip grid authoring

- **WHEN** a composer edits a bin or reorders scenes
- **THEN** the revised grid survives save and reload and undo restores the prior contents and identities

#### Scenario: Reject stale clip grid authoring actions

- **WHEN** an old target or invalid draft is submitted
- **THEN** the project and redo branch remain intact

### Requirement: Clip transfers in the workbench

The Clips panel SHALL support clip transfers through project-scoped controls. Transfer eligible library SoundObjects and root Track placements to bins through drag and the shared clipboard, move or copy bins, and place clips and finite scene passes back at an explicit Score beat. Reject placement conflicts before publication.

#### Scenario: Apply clip transfers

- **WHEN** a composer drops or pastes a supported item, or confirms a previewed Score placement
- **THEN** the independent destination survives save and undo removes the complete transfer

#### Scenario: Reject stale clip transfers actions

- **WHEN** a scene pass collides with authored material or the target changes
- **THEN** no partial placement or displaced material is published

### Requirement: Clip and scene launch in the workbench

The Clips panel SHALL support clip and scene launch through project-scoped controls. Launch supported pitched clips or scenes, stop one Track or all Clips, and show pending and applied changes using the negotiated shared engine. Respect quantization, loop and one-shot behavior.

#### Scenario: Apply clip and scene launch

- **WHEN** a supported row is launched
- **THEN** occupied bins start at the agreed boundary, Stop releases its Track and blanks retain previous playback

#### Scenario: Reject stale clip and scene launch actions

- **WHEN** a request is cancelled, superseded or rejected
- **THEN** no speculative playing state survives and no second performer starts

### Requirement: Score and Clips handoff in the workbench

The Clips panel SHALL support score and clips handoff through project-scoped controls. Launch over a playing Score and return to Score at the running position. Support starting from Clips and joining the Score on the same owner. Verify cancellation, replay and explicit failure.

#### Scenario: Apply score and clips handoff

- **WHEN** a playing Track switches to a clip and returns
- **THEN** other Tracks keep playing and the returning Track follows the Score clock without restart

#### Scenario: Reject stale score and clips handoff actions

- **WHEN** a reply belongs to an earlier performance
- **THEN** it cannot update a newer run or revive a stopped source

### Requirement: Live Master effect insertion during project playback

The Player SHALL negotiate `qualified-live-mixer-start-v1`, `live-mixer-v2` and `live-mixer-instr-v1` and reconcile eligible committed revisions without restarting the performance. Reserve the initially empty Master post-effect site for a qualified stereo mix. Insert a compatible gain effect, bypass or remove it, and hear the committed chain without a restart.

#### Scenario: Apply a compatible revision

- **WHEN** a compatible edit is committed during an eligible performance
- **THEN** the active owner can adopt the prepared revision and its audible result is confirmed before reporting success

#### Scenario: Reject an invalid revision

- **WHEN** a revision cannot be proven compatible or is stale
- **THEN** the last confirmed state is preserved or the uncertain pass is retired and a later performance cannot consume the stale request

#### Scenario: Older engine

- **WHEN** the selected engine cannot start a qualified live mixer
- **THEN** use ordinary playback before any sound begins and never launch a second performance after a successful start

### Requirement: Live instrument replacement during project playback

The Player SHALL negotiate `live-orchestra-v1` and replace the eligible numeric GenericInstrument or fixed-control BlueSynthBuilder body in an existing single-assignment scheduled performance only on explicit Apply to Audio. It MUST preserve the running performance and held notes on success and definitive refusal. New attacks use the confirmed definition.

#### Scenario: Apply a compatible revision

- **WHEN** the composer presses Apply to Audio or Cmd/Ctrl+Shift+Enter in the focused eligible Orchestra body
- **THEN** Blue settles the matching pending edit once through project history and submits only the matching committed body, including when it was already saved
- **AND** the action itself creates no extra history entry and success requires a performer receipt

#### Scenario: Edit independently of audio

- **WHEN** the body changes in a draft, on ordinary project Apply, Save, selection settlement, Undo, Redo or another project command
- **THEN** Blue does not submit a replacement and still delivers eligible manual controls, gates and scheduled note moves
- **AND** returning to the confirmed body clears its Modified indication regardless of project dirtiness

#### Scenario: Identify the selected body

- **WHEN** the composer views an Orchestra body during playback
- **THEN** Blue shows Modified for different eligible text, Applying for its pending request, Failed with the reason for the matching definitive failure or Next Play with a reason for an unsupported change
- **AND** a matching confirmed body has no pending indication and stopped playback cannot inherit a prior pass's status

#### Scenario: Continue editing during preparation

- **WHEN** the user edits again, switches assignments or moves the editor between frames during a request
- **THEN** a receipt updates only the submitted version on its original pass and cannot mark newer text as applied or failed, trigger another submission or retarget another owner
- **AND** reopening the same editor reflects the actual confirmed version

#### Scenario: Reject an invalid revision

- **WHEN** a revision cannot be proven compatible or is stale
- **THEN** the last confirmed state is preserved or the uncertain pass is retired and a later performance cannot consume the stale request
- **AND** rejected source remains editable and can be corrected and explicitly reapplied without restarting a healthy pass

### Requirement: Live mixer routing during project playback

The Player SHALL negotiate `live-mixer-routing-v1` and reconcile eligible committed revisions without restarting the performance. Reassign a channel output between eligible fixed mixer destinations. Preserve a complete acyclic graph and the playing score during publication.

#### Scenario: Apply a compatible revision

- **WHEN** a compatible edit is committed during an eligible performance
- **THEN** the active owner can adopt the prepared revision and its audible result is confirmed before reporting success

#### Scenario: Reject an invalid revision

- **WHEN** a revision cannot be proven compatible or is stale
- **THEN** the last confirmed state is preserved or the uncertain pass is retired and a later performance cannot consume the stale request

#### Scenario: Keep the live Master effect when switching a destination

- **WHEN** the source changes between an existing Subchannel and Master on an eligible session
- **THEN** the joint route and effect candidate retains the current Master Post owner and independent fader controls

#### Scenario: Engine supports only fixed inserts

- **WHEN** the engine refuses the optional routing capability before playback but supports fixed live effects
- **THEN** the same authored mix can play with fixed live insertion still available

### Requirement: Blue Share library workflow

The desktop SHALL provide separate import, export and management actions for instruments, effects and SoundObjects.

#### Scenario: Bring an item into the library

- **WHEN** a supported detail is explicitly imported
- **THEN** one independent copy appears in its library and the open project is unchanged

#### Scenario: Control remote writes

- **WHEN** an authenticated contributor confirms publication or removal
- **THEN** the selected item is used once and an uncertain outcome requires reconciliation

#### Scenario: Preserve data on failure

- **WHEN** a detail, category or publication request fails
- **THEN** the failure is visible without replacing an unrelated selection or changing the project

### Requirement: Managed virtual MIDI input

The desktop SHALL bind managed notes to the active performance and never reroute a release after a target change.

#### Scenario: Play and release

- **WHEN** an eligible keyboard press is released
- **THEN** the matching voice ends and other held voices continue

#### Scenario: Decline unavailable playback

- **WHEN** project audio is unavailable
- **THEN** the keyboard cannot report a successful attack or claim a device

#### Scenario: End a performance

- **WHEN** an input owner is retired
- **THEN** pending notes cannot sound in the next performance

#### Scenario: Retire physical input

- **WHEN** the user explicitly connects a macOS MIDI source and later hides the panel, changes project or uses All Notes Off
- **THEN** the old connection cannot replay queued packets into the next performance and the user must reconnect

### Requirement: Blue Live performance workspace

The desktop SHALL keep Blue Live content in project history and submit eligible cells through managed input. Preparation MUST run off the UI thread and be cancellable.

#### Scenario: Edit a cell

- **WHEN** an edit is accepted
- **THEN** undo restores the prior content and the redone content survives a save and reload

#### Scenario: Trigger a batch

- **WHEN** selected cells are available to the powered project
- **THEN** all eligible notes enter the same managed owner or the batch is rejected

#### Scenario: Retire a repeat

- **WHEN** the project or performance is replaced
- **THEN** the prior repeat cannot trigger again

#### Scenario: First Repeat click

- **WHEN** Repeat is pressed on a powered project whose preference is off
- **THEN** the preference is saved and the repeat stays armed

#### Scenario: Queued notes survive arming

- **WHEN** Repeat is armed while a triggered batch waits for the engine
- **THEN** the batch still sounds

#### Scenario: Replaced trigger

- **WHEN** a trigger replaces one whose script is running
- **THEN** that script finishes within its time limit, its notes are dropped and the session is kept

#### Scenario: Scripts keep their state

- **WHEN** several triggers or beats run scripts while Project Audio stays on
- **THEN** they share one session and On Load runs once

#### Scenario: Edit during preparation

- **WHEN** a project edit other than the Repeat preference discards a manual trigger
- **THEN** the desktop reports that the project changed

#### Scenario: Cancel preparation

- **WHEN** the user stops, panics, presses Escape, turns Project Audio off, edits the project or closes it during preparation
- **THEN** its result is discarded and no note sounds

### Requirement: Ordered live Master effects

The desktop SHALL preserve the playing owner while adopting qualified ordered Master post effects.

#### Scenario: Change the order

- **WHEN** a qualified swap and gain exchange positions
- **THEN** audio reflects their new order without a restart

#### Scenario: Reject an incompatible processor

- **WHEN** processing cannot be prepared
- **THEN** the prior confirmed chain remains audible and controllable

### Requirement: Multiple live mixer destinations

The desktop SHALL route compatible channels across multiple installed mixer destinations during playback.

#### Scenario: Reroute a channel

- **WHEN** a channel moves between qualified Subchannels
- **THEN** its audio follows the new route while independent channels continue

#### Scenario: Reject unsafe routing

- **WHEN** an edit references a missing destination or creates feedback
- **THEN** the installed graph remains unchanged

### Requirement: Shared managed playback ownership

The desktop SHALL coordinate eligible Score playback with powered project input on the same engine pass.

#### Scenario: Powered join

- **WHEN** the user plays an eligible score while project input is ready
- **THEN** Score joins the existing pass with input available and a stale request cannot target another pass

#### Scenario: Independent input release

- **WHEN** input is released or panicked while the score participates
- **THEN** the application releases input notes without starting another engine or restarting Score

### Requirement: Example projects from the user's copy

Blue SHALL keep a copy of its bundled examples in a folder that the user can write to and open examples from that copy. An update of the copy SHALL NOT replace or remove a file that the user changed.

#### Scenario: First use

- **WHEN** a user chooses Open Example Project for the first time
- **THEN** the examples are copied and a file selector opens in the copied folder

#### Scenario: Open and save

- **WHEN** the user chooses an example
- **THEN** the copied file opens as an editable project, finds its audio files and is updated by Save

#### Scenario: Update

- **WHEN** a new version of Blue has different examples and the user accepts the update
- **THEN** new and unedited examples are updated and the user's changed files stay

#### Scenario: Copy fails

- **WHEN** the examples cannot be copied completely
- **THEN** a message gives the reason and no partial library is used

### Requirement: File sources and project reversion

The desktop SHALL open supported sources without overwriting them and confirm a destructive reload of a saved project.

#### Scenario: Source import

- **WHEN** the user accepts an eligible Csound source
- **THEN** a new editable project opens with a separate save destination

#### Scenario: Project reversion

- **WHEN** the confirmed current document can be reloaded
- **THEN** the new session uses the disk contents with fresh history and playback stopped

#### Scenario: Rejected replacement

- **WHEN** loading fails or the request becomes stale
- **THEN** pending work is retained

### Requirement: Standard MIDI file import

The desktop SHALL import supported standard MIDI files into an independent unsaved project.

#### Scenario: Import MIDI

- **WHEN** the user confirms a valid positive PPQ sequence
- **THEN** the notes keep track and channel identity, timing, pitches and velocities through save and reload

#### Scenario: Cancelled import

- **WHEN** the user cancels the picker or conversion
- **THEN** the source and current project are untouched

### Requirement: Render to Disk and CSD export

The desktop SHALL export the disk profile CSD or render supported projects to verified audio in the container selected by the output extension or Program Settings.

#### Scenario: Successful rendering

- **WHEN** a valid render finishes
- **THEN** the chosen new file contains verified audio and the project stays unchanged

#### Scenario: Extension and setting

- **WHEN** the output name has a recognized audio extension
- **THEN** the file uses that container, and a name without a recognized extension uses the configured format

#### Scenario: Unsupported output

- **WHEN** the selected container cannot store the configured sample format
- **THEN** Blue explains the conflict before starting the engine

#### Scenario: Failure or cancellation

- **WHEN** the render is cancelled or a conflicting destination appears
- **THEN** an existing file survives and private staging is cleaned up

### Requirement: Freeze and Unfreeze Score objects

The desktop SHALL offer reversible single-placement Freeze and Unfreeze with owned media and a retained source.

#### Scenario: Freeze succeeds

- **WHEN** an eligible render finishes in the same project context
- **THEN** the original placement identity wraps the authored source and a validated, managed PCM16 WAV regardless of the general disk format

#### Scenario: Restore without media

- **WHEN** a user unfreezes a retained original with missing audio
- **THEN** history restores the authored source without requiring that audio

#### Scenario: Reject stale work

- **WHEN** a cancelled or stale render finishes
- **THEN** the completion cannot replace a placement or overwrite existing media

### Requirement: Preview and relink Track audio

The desktop SHALL show a time-aligned Track waveform and permit a verified replacement of the selected recording.

#### Scenario: Relink one source

- **WHEN** a replacement fits the selected clip and access scope
- **THEN** the project can save and undo the relink without changing neighboring clips

#### Scenario: Delayed reply

- **WHEN** the target changes before a read returns
- **THEN** the stale result cannot change the new selection or replace its preview

### Requirement: Author Track audio clips

The desktop SHALL create and edit authorized audio on a Track through reversible gestures.

#### Scenario: Release a drag

- **WHEN** a valid preview ends in the same Score
- **THEN** a single operation changes only the selected clip

#### Scenario: Cancel or invalidate a drag

- **WHEN** the user cancels or the placement becomes stale
- **THEN** the preview disappears without changing history

#### Scenario: Trim under an envelope

- **WHEN** the shorter duration cannot accommodate both fades
- **THEN** the edit is rejected without truncating either fade

### Requirement: Calibrate and stretch Track audio clips

The desktop SHALL support fitting an authorized finite Track excerpt to beats and changing its playback speed mode through project history.

#### Scenario: Confirm the beat count

- **WHEN** the user fits a valid excerpt
- **THEN** its calibrated duration and speed mode survive undo, redo and reload, with Sync as the initial mode and an existing Re-Pitch choice retained

#### Scenario: Cancel or invalidate

- **WHEN** the user cancels, the selection changes or the project advances before confirmation
- **THEN** the draft cannot change the project

#### Scenario: Render an excerpt

- **WHEN** a calibrated clip plays over a supported constant tempo
- **THEN** Sync preserves pitch and Re-Pitch follows the playback rate while both respect the selected source range

### Requirement: Opt-in native MIDI device adapter

The desktop SHALL keep native MIDI discovery opt-in and deliver notes only for an explicitly connected device in a qualified project session.

#### Scenario: Open the panel

- **WHEN** a project opens MIDI Input
- **THEN** no scan or connection occurs until requested

#### Scenario: Lose a device

- **WHEN** a source is lost, a callback overflows or a run is replaced
- **THEN** the retired input cannot deliver new notes, held voices release and reconnect requires explicit action

#### Scenario: Unqualified backend

- **WHEN** the target cannot reliably detect loss or support managed audio
- **THEN** the application explains the limitation and does not start an unsafe session

### Requirement: Score Object Test and Piano Roll interaction

The desktop SHALL separate generated score inspection, temporary note audition and local Piano Roll magnification.

#### Scenario: Test a score object

- **WHEN** a supported editor requests Test
- **THEN** show the selected object's generated score or a diagnostic without starting audio or changing project history

#### Scenario: Audition a pitch

- **WHEN** a user auditions a pitch in an eligible running session and then releases or cancels it
- **THEN** retire that audition without redirecting it to another project or run

#### Scenario: Audition selected ScoreObjects

- **WHEN** Playback → Audition ScoreObjects is invoked with an eligible Score selection
- **THEN** play a disposable selection with looping off, protect exclusive rendering and leave the project and its generated CSD intact

#### Scenario: Change roll magnification

- **WHEN** the focused Notes canvas receives an eligible local zoom shortcut
- **THEN** change the appropriate roll dimension through history without changing application magnification

### Requirement: Comment, AudioFile and External score editors

The desktop SHALL expose Comment, External and AudioFile creation and editing through the Score and project history.

#### Scenario: Edit text

- **WHEN** a valid Comment or External text edit is applied
- **THEN** preserve its content and identity across undo, redo and XML reload without executing a new external process

#### Scenario: Browse for audio

- **WHEN** a source is chosen for the same AudioFile and revision
- **THEN** apply the path and object name together, preserving duration and Csound post code

#### Scenario: Reject a stale reply

- **WHEN** the target or project has changed before the chooser completes
- **THEN** make no change to either object

### Requirement: LineObject and ZakLineObject editors

The desktop SHALL support direct Score authoring of LineObject and ZakLineObject through typed reversible edits.

#### Scenario: Edit a curve

- **WHEN** a user moves a point and releases it on an eligible line
- **THEN** apply one validated change retaining line identity and endpoint constraints

#### Scenario: Cancel an edit

- **WHEN** a gesture is cancelled or a stale editor publishes a change
- **THEN** leave the committed curve and redo branch unchanged

#### Scenario: Edit a Zak line

- **WHEN** the channel or space is edited
- **THEN** retain the other definitions and preserve the channel through save and reload

### Requirement: JMask and TrackerObject editing

The desktop SHALL allow supported JMask and TrackerObject placements to be created and edited with reversible project operations.

#### Scenario: Edit supported generation settings

- **WHEN** valid generator settings are applied
- **THEN** preserve unrelated parameters and use the new settings on generation

#### Scenario: Edit the grid

- **WHEN** a valid Tracker edit is committed
- **THEN** retain unedited authored cells in order and restore the prior grid on Undo

#### Scenario: Reject invalid changes

- **WHEN** validation fails or the placement is stale
- **THEN** preserve the project and history branch

### Requirement: Machine editing and private automation

The desktop SHALL support creation and editing of Machine placements and their private automation through project history.

#### Scenario: Edit one of two Machines

- **WHEN** two placements use the same parameter ID and one line changes
- **THEN** only the selected private line changes and undo restores the original points

#### Scenario: Preserve inactive content

- **WHEN** a valid output change hides a score or instrument
- **THEN** switching back preserves its saved values

#### Scenario: Reject invalid data

- **WHEN** a control or output combination conflicts with the Machine contract
- **THEN** report the problem without publishing a partial change

### Requirement: Scripted score object editors

The desktop SHALL edit Python, JavaScript and Clojure Score objects through history without implicitly starting an interpreter.

#### Scenario: Edit a script

- **WHEN** a user changes code or its process-on-load flag and applies the edit
- **THEN** preserve other placements and recover the previous source and flag on undo

#### Scenario: Open existing Clojure

- **WHEN** a Clojure placement is selected without an execution host
- **THEN** display and allow editing the retained code without requiring a Java process

### Requirement: Score note processor chains

The desktop SHALL edit ordered Score note processor chains through project history, both in staged dialogs and inline in Score Object Properties for eligible placements.

#### Scenario: Save a chain

- **WHEN** a user edits and reorders processors and saves
- **THEN** use that order on the next generation and make one reversible project edit

#### Scenario: Dismiss or reject

- **WHEN** a user cancels or the captured target is stale or invalid
- **THEN** preserve the committed chain and undo branch

#### Scenario: Inspect a placement

- **WHEN** a composer selects one eligible placement, including a nested placement or Instance
- **THEN** show its own chain or empty state below Repeat Point, or alone if general properties are unavailable
- **AND** omit unsupported chains and recompute eligibility on Machine mode changes

#### Scenario: Edit in Properties

- **WHEN** the composer selects a row or opens the list context menu by pointer or keyboard, including over empty space
- **THEN** provide only ▲ ▼ + − in the toolbar with accessible names, disabled boundaries and every supported family under +
- **AND** offer Copy, Cut, Paste, Clear, Import and Save As… in the context menu with unavailable actions disabled
- **AND** opening menus, selection and copying leave project history unchanged

#### Scenario: Accept an inline change

- **WHEN** the composer accepts a parameter, chain or preset edit
- **THEN** commit one reversible change without changing other scopes or referenced definitions
- **AND** preserve the accepted order across reload and generation
- **AND** reject invalid, composing, cancelled or stale input without publishing partial changes

### Requirement: Score selection transformations

The desktop SHALL offer atomic transformations and conversions for eligible Score selections.

#### Scenario: Align selected blocks

- **WHEN** the user aligns multiple eligible placements
- **THEN** update the selection as a single undoable edit and leave other placements unchanged

#### Scenario: Convert a phrase

- **WHEN** the user converts an eligible selection into a PolyObject
- **THEN** preserve relative timing and allow restoration of original identities by undo

#### Scenario: Stale selection

- **WHEN** a menu or shift dialog refers to an old selection or document
- **THEN** make no partial change

### Requirement: Project workspace without prototype panels

The desktop SHALL open editable scores without prototype panels and preserve project diagnostics.

#### Scenario: Open a project

- **WHEN** an editable project opens with a fresh layout
- **THEN** Score and Project Properties are present without Project details or a default Generated CSD tab

#### Scenario: Restore a saved layout

- **WHEN** an old layout includes retired identifiers
- **THEN** retain surviving panel identities and avoid empty frames

#### Scenario: Inspect output

- **WHEN** a project has warnings or a standalone source has parser status
- **THEN** make that information available in Output

### Requirement: Project utility panels

The desktop SHALL offer independent Markers, Scratch Pad and Undo History panels for editable projects.

#### Scenario: Navigate and edit markers

- **WHEN** a user changes a marker from the list
- **THEN** update the matching score marker through reversible edits and keep navigation independent of history

#### Scenario: Reopen project notes

- **WHEN** a user edits multiline notes and Word Wrap and saves
- **THEN** reopen with the saved text and wrap choice and undo changes independently

#### Scenario: Inspect a history branch

- **WHEN** a user undoes a saved edit and commits another edit
- **THEN** show the new branch and current position without presenting the abandoned redo state as saved

### Requirement: Media utility panels

The desktop SHALL provide on-demand local file inspection and preview without modifying project history.

#### Scenario: Open a media file

- **WHEN** a supported file is chosen from the directory tree
- **THEN** reveal its existing tool in the owning project without duplicating a panel

#### Scenario: Inspect a SoundFont

- **WHEN** the selected file has valid SoundFont metadata
- **THEN** list its instruments and presets with the relevant indices and copy commands

#### Scenario: Preview a recording

- **WHEN** a supported recording is opened
- **THEN** show its waveform and metadata, support seeking and release preview on teardown

#### Scenario: Replace a selection

- **WHEN** an earlier file finishes loading after a newer selection
- **THEN** ignore the stale result and preserve the current view

### Requirement: Program preferences and application information

The desktop SHALL provide application settings distinct from Project Properties, an About window and access to the local Blue Manual.

#### Scenario: Apply validated defaults

- **WHEN** an author applies valid defaults and creates a project
- **THEN** the new clean document uses the defaults and previously open projects retain their content and history

#### Scenario: Cancel and validation

- **WHEN** input is invalid, saving fails or a draft is cancelled
- **THEN** the previous preferences remain in force

#### Scenario: Application information

- **WHEN** the user selects About Blue or Blue Manual
- **THEN** the corresponding window or local documentation opens, with an actionable diagnostic if documentation is unavailable

### Requirement: Code utilities and project consoles

The desktop SHALL offer Csound text utilities, reusable code snippets and project-local consoles that clearly report unavailable interpreters.

#### Scenario: Convert and edit text

- **WHEN** the author converts score table text or edits local Csound options
- **THEN** the original input is preserved on failure and only an explicit save can replace the options file

#### Scenario: Publish snippets

- **WHEN** the author edits a repository entry
- **THEN** its code and tree position persist outside project history, with stale edits rejected

#### Scenario: Project scope

- **WHEN** the user opens a script console
- **THEN** it identifies the selected runtime, refuses unavailable execution and retires any granted session on project replacement

### Requirement: Local control services

The desktop SHALL offer opt-in OSC controls on all IPv4 interfaces with a network-control warning, plus an independently enabled, authenticated loopback MCP service with explicit status and shutdown. The MCP summary SHALL be read-only. A credential alone SHALL NOT authorize project edits, transport or disk rendering. The MCP permission prompt rules apply separately to these operations.

#### Scenario: Local control

- **WHEN** the user enables OSC and sends a supported message
- **THEN** the selected project routes the command through its normal transport handlers, respecting active dialogs and unavailable actions

#### Scenario: Read-only summary

- **WHEN** a local MCP client supplies the current credential and requests a summary
- **THEN** it receives committed project information or a diagnostic, with no evaluation or mutation

#### Scenario: Stop and rebind

- **WHEN** the user stops a service or changes its binding
- **THEN** queued work for the old listener cannot complete against a new project or service

#### Scenario: A summary client requests an edit

- **WHEN** an authenticated MCP client may read the project summary but lacks permission to edit
- **THEN** a summary read cannot change the project and the edit cannot proceed without a valid user grant

### Requirement: Selected Track playback and scheduled media

The desktop SHALL display and audition the selected AudioClip independently and preserve eligible source offsets in managed playback.

#### Scenario: Selected preview

- **WHEN** the user previews one linked Track clip
- **THEN** the isolated playback uses its authored region and excludes other Score placements while retaining project-wide compilation context without changing history

#### Scenario: Scheduled excerpt

- **WHEN** a supported original-speed excerpt is played through prepared media
- **THEN** the engine starts at the correct source offset and respects the range, or declines preparation before publication

### Requirement: Desktop qualification boundaries

The desktop SHALL report platform support before attempting managed playback discovery and maintain a reproducible desktop qualification workflow.

#### Scenario: Unavailable transport

- **WHEN** a platform lacks the managed transport
- **THEN** the support diagnostic precedes discovery of any executable or dynamic library

#### Scenario: Qualification record

- **WHEN** desktop checks are recorded
- **THEN** build, headless, real null-engine and physical coverage remain distinct per platform

### Requirement: OSC datagram storage lifetime

Blue SHALL reuse one receive buffer per OSC listener and decode only bytes received.

#### Scenario: Packet boundary

- **WHEN** a short datagram follows a longer one
- **THEN** only the new packet contributes to dispatch and malformed input is ignored

#### Scenario: Restart

- **WHEN** the listener stops and rebinds
- **THEN** no old packet reaches the replacement binding

### Requirement: Responsive local MCP service

Blue SHALL bound simultaneous local MCP work and allow an independent request to progress past one stalled client.

#### Scenario: Progress

- **WHEN** one client stalls in a partial request
- **THEN** a second valid ping can finish before the first client releases its connection

#### Scenario: Teardown

- **WHEN** the listener stops with partial requests
- **THEN** all workers retire and pending requests cannot retarget a new project

### Requirement: Stable timeline presentation roles

Blue SHALL name fixed timeline colors by role without changing displayed values.

#### Scenario: Same state

- **WHEN** the timeline displays the same project and zoom before and after the refactor
- **THEN** the fixed colors and authored colors render identically

### Requirement: Desktop outcome attribution

Blue SHALL record compile, playback and offline audio evidence independently by exact original path and digest.

#### Scenario: No inherited playback

- **WHEN** two paths share bytes but only one has evidence
- **THEN** the other path has no inferred desktop outcome

#### Scenario: Missing evidence

- **WHEN** a verified result lacks an evidence reference
- **THEN** the import fails

### Requirement: Cumulative authoring comparison

Blue SHALL compare the same authoring workflow against Electron with per-step results. The desktop comparison SHALL include one continuous project created through the controls from Welcome, with no imported project, injected edits or hand-authored XML in the interaction path.

#### Scenario: Evidence boundaries

- **WHEN** a typed action substitutes for an interaction
- **THEN** the result records that limitation and keeps the unmatched step open

#### Scenario: Render

- **WHEN** playback and rendering are measured
- **THEN** the evidence distinguishes output bytes from audible or physical checks

#### Scenario: Compose and revise from Welcome

- **WHEN** the composer starts a new project, adds instruments, groups and layers, enters distinct notes in a PianoRoll inside a nested PolyObject, creates a sibling PatternObject, changes tempo and meter and reorders a group and layer
- **THEN** the intended assignments, nesting, order, notes, steps and timing are retained
- **AND** undoing and redoing a note edit and a layer edit independently restores their corresponding states and preserves the edited targets

#### Scenario: Return to the saved composition

- **WHEN** the composer saves that project, makes a further edit, undoes it to clean, closes the project and reopens the saved file
- **THEN** the reopened project is clean with the same authored order, targets, maps and generated events
- **AND** the evidence identifies simulated input, picker substitutions, native interactions and blocked steps separately for each application

#### Scenario: Choose a placement time behavior or time format

- **WHEN** a composer opens an enabled time choice by clicking its label, center or chevron
- **THEN** the same named selector opens across the displayed field
- **AND** Escape dismisses it without an edit and a disabled control does not accept a choice

### Requirement: Profile-specific CSD inspection

Blue SHALL display the requested disk or realtime CSD in a read-only dialog from the current project.

#### Scenario: Distinct profiles

- **WHEN** the project has distinct sample rates
- **THEN** each action shows its own generated text without starting playback or writing a file

#### Scenario: Dismiss

- **WHEN** the user closes the dialog during compilation
- **THEN** work is cancelled and cannot reopen the dialog

### Requirement: Render completion actions

Blue SHALL offer Render to Disk and Play and Render to Disk and Open beside Render to Disk.

#### Scenario: Completion

- **WHEN** the selected destination is published
- **THEN** the requested action uses that completed file once

#### Scenario: Playable output

- **WHEN** Render to Disk and Play is requested with an output that the Audio Player cannot read
- **THEN** Blue explains the limit before rendering

#### Scenario: Cancellation

- **WHEN** publication fails or is cancelled
- **THEN** no playback, reveal or external command occurs

### Requirement: Independent playback start preference

Blue SHALL persist both follow preferences and apply the start rule to a confirmed new performance.

#### Scenario: Preferred start

- **WHEN** follow-on-start is enabled and follow was saved off
- **THEN** a confirmed performance starts following without overwriting the saved choice

#### Scenario: Disabled

- **WHEN** follow-on-start is off
- **THEN** a new performance uses the saved follow choice

### Requirement: Effects library command

Blue SHALL route Tools → Effects Library through the existing project library panel with the Effect filter.

#### Scenario: Repeat

- **WHEN** the user opens Effects Library twice
- **THEN** one editor is focused with the effect filter active

### Requirement: Zak audition isolation

Blue SHALL preserve selected Zak lines and audible readers in an isolated audition snapshot.

#### Scenario: Audition

- **WHEN** the user auditions a Zak line and a sound driven by that channel
- **THEN** the captured signal follows the selected control and unrelated placements stay silent

### Requirement: Java placement test preview

Blue SHALL use current draft source and On Load settings without editing the project or starting audio.

#### Scenario: Pending draft

- **WHEN** the selected script has an uncommitted valid change
- **THEN** Test uses the change without publishing it to project history

#### Scenario: Late response

- **WHEN** the test target is no longer current
- **THEN** no preview appears for the new selection

### Requirement: JavaScript score test

Blue SHALL test only the selected JavaScript placement and its initialization in a fresh granted session.

#### Scenario: Current placement

- **WHEN** the user requests Test on an authorized placement
- **THEN** only that placement runs and a read-only score appears

#### Scenario: Retirement

- **WHEN** the placement changes or the request is cancelled
- **THEN** no late result can replace the current preview

### Requirement: Project JavaScript console

Blue SHALL evaluate one command at a time in an isolated project console and support reset.

#### Scenario: State

- **WHEN** the user evaluates two commands in one authorized console
- **THEN** the second command can read the first command’s definitions

#### Scenario: Reset

- **WHEN** the user resets during evaluation
- **THEN** the previous session cannot publish further results or share bindings with the new session

### Requirement: Family specific score previews

Blue SHALL expose the applicable editor Test controls and route the selected draft through isolated note generation or an explicit runtime diagnostic.

#### Scenario: Local result

- **WHEN** a supported object is tested
- **THEN** the selected notes appear in Generated Score without changing history or starting playback

#### Scenario: Unavailable runtime

- **WHEN** a command requires an ungranted service
- **THEN** an explicit diagnostic replaces any stale output without executing the command

### Requirement: Selection audition playback ownership

Blue SHALL maintain one playback owner when starting or interrupting a selection audition with another project audio request. A detached selection snapshot SHALL clear Score layer and Track mute and solo on the retained paths while preserving authored Mixer gates, routing and tails.

#### Scenario: Competing playback

- **WHEN** another playback mode owns the project
- **THEN** a handoff must preserve a single performer and retire obsolete responses

#### Scenario: Interrupted audition

- **WHEN** the user stops during preparation or performance
- **THEN** no late preparation may restart playback or retain active voices

#### Scenario: An isolated selection is muted in the arrangement

- **WHEN** a composer auditions a selection from a muted layer or Track after any required draft settlement
- **THEN** only the preview removes the retained layer or Track gate, a muted Mixer master remains muted and the source document and history stay unchanged

### Requirement: JMask generator and modifier controls

Blue SHALL expose generator-specific settings, applicable modifiers and tables from the parameter row.

#### Scenario: Generator controls

- **WHEN** the composer chooses a generator
- **THEN** its applicable parameters and modifiers can be edited

#### Scenario: Preview

- **WHEN** a valid draft changes a value
- **THEN** Test samples it without committing the edit

### Requirement: Tracker track and column authoring

Blue SHALL provide track column creation, selection, configuration, ordering and deletion with validated history edits.

#### Scenario: Column edit

- **WHEN** a valid column change is applied
- **THEN** the track and affected row cells update atomically and undo restores both

#### Scenario: Invalid content

- **WHEN** a change conflicts with existing data or a draft is cancelled
- **THEN** no partial change reaches the project

### Requirement: Tracker keyboard note entry

Blue SHALL provide focused Tracker note entry, octave adjustment, navigation and shortcut controls using Electron behavior.

#### Scenario: Keyboard notes

- **WHEN** a note key is mapped in an eligible column
- **THEN** the editor writes the expected value with the selected octave

#### Scenario: Input isolation

- **WHEN** an ordinary text field has focus
- **THEN** grid commands do not consume its text

### Requirement: Private Machine interface controls

Blue SHALL render the placement-owned BSB interface using the shared layout and route eligible edits and preset recall through typed history.

#### Scenario: Same private IDs

- **WHEN** two placements use the same widget and parameter IDs
- **THEN** an edit updates only the selected placement

#### Scenario: Preset recall

- **WHEN** a valid preset is recalled and undone
- **THEN** the widget bindings and generated output follow history

#### Scenario: Cancellation

- **WHEN** a gesture is interrupted by selection or a stale frame
- **THEN** no update reaches another placement

### Requirement: Machine automation point gestures

Blue SHALL support placement-local point gestures and retain the correct phase and parameter throughout each gesture.

#### Scenario: Gesture end

- **WHEN** a value or point drag finishes
- **THEN** the result is one undoable edit to the intended parameter

#### Scenario: Cancel

- **WHEN** the gesture is cancelled or loses its target
- **THEN** the original values are retained

### Requirement: Complete Note Processor parameters and presets

Blue SHALL make processor parameter and preset workflows available for every supported family, with a focused code editor for Python and visible tuning details.

#### Scenario: Detached preset

- **WHEN** a user imports a named chain
- **THEN** the processors append as independent rows and the stored template remains unchanged

#### Scenario: Pending edits

- **WHEN** a processor field is invalid or composing
- **THEN** no partial preset or chain is published

#### Scenario: Python source

- **WHEN** the user edits or cancels a nested code draft
- **THEN** only accepted source enters the pending chain

### Requirement: Convert script placements and paste instruments as Machines

Blue SHALL offer guarded conversion of one eligible Python or External placement and paste a copied BlueSynthBuilder instrument as an independent Machine on a compatible layer.

#### Scenario: Script conversion

- **WHEN** the selected placement remains current through confirmation
- **THEN** its script becomes Machine source and no script is executed

#### Scenario: Cancelled conversion

- **WHEN** the confirmation is dismissed or stale
- **THEN** the Score and history remain unchanged

#### Scenario: Instrument transfer

- **WHEN** a BSB instrument is pasted twice
- **THEN** each Machine has independent controls and UDO identities with no new mixer routes

### Requirement: Grouped user-defined opcode operations

Blue SHALL offer range and toggle selection, grouped up and down movement and guarded removal in the project and embedded UDO workspaces.

#### Scenario: Reorder

- **WHEN** several rows move together
- **THEN** their relative order and identities survive undo and redo

#### Scenario: External caller

- **WHEN** a surviving definition depends on one of the selected definitions
- **THEN** removal is rejected without a partial edit

#### Scenario: Single-row operations

- **WHEN** a multiple selection is active
- **THEN** commands requiring one source cannot consume an arbitrary member

### Requirement: Standalone library opcode conversion

Blue SHALL allow conversion between Classic and Modern syntax in the library draft and derive recursive completion from that draft alone.

#### Scenario: Convert in a draft

- **WHEN** a valid signature changes style
- **THEN** the converted source stays in the draft until explicit Save

#### Scenario: Invalid conversion

- **WHEN** conversion would lose a signature or body
- **THEN** the previous style and draft stay available

#### Scenario: Isolated completion

- **WHEN** a project also contains declarations
- **THEN** only the detached library declaration supplies the local UDO context

### Requirement: BSB group and text bounds

Blue SHALL compare rendered and configured bounds for nested groups including padding, title, controls, banks, zoom and hit testing. Instrument and effect canvases SHALL preserve authored dimensions and text sizes while deriving each group axis from its own minimum and all resolved children. Design and performance SHALL use consistent displayed extents after accounting for the active group origin.

#### Scenario: Nested groups

- **WHEN** a control exceeds its configured group
- **THEN** all ancestors reserve the child extent with padding and preserve the control hit boundary

#### Scenario: Mixed caption

- **WHEN** a native or missing family occurs beside another styled run
- **THEN** the next run starts at the previous run's actual advance

#### Scenario: Different children determine the two group edges

- **WHEN** a line selector and an XY control with a readout extend different edges of a nested group
- **THEN** each ancestor reserves both extents with its own padding and counts each title, selector and readout once
- **AND** scrolling, zooming and navigating into the group preserve the displayed control boundaries without changing stored dimensions
- **AND** the visible selector remains usable and pressing the XY readout does not drag the plane

#### Scenario: Small authored text and alternate choices

- **WHEN** a composer switches between short and long dropdown choices beside a small styled label with a missing face
- **THEN** the trigger reserves the widest choice at its authored size and keeps the same bounds across selections
- **AND** the label retains its authored size and emphasis with a fallback face

### Requirement: BSB designer and performance gestures

Blue SHALL allow a live design preview to extend the canvas without losing its drag or changing the document early.

#### Scenario: Expand preview

- **WHEN** a designer drags beyond the committed edge
- **THEN** the preview is visible and a release publishes one edit while Escape restores the original extent

#### Scenario: Stale gesture

- **WHEN** the owner or projection changes during a gesture
- **THEN** a late reply cannot publish against the new state

#### Scenario: Focused axis

- **WHEN** a keyboard gesture targets one axis
- **THEN** its supported keys affect only the intended value

### Requirement: BSB preset generation and persistence

Blue SHALL verify recall through the editor and check the generated parameter value in the next render.

#### Scenario: Recall

- **WHEN** a performer selects a preset with a different bound value
- **THEN** the generated instrument uses the recalled value

#### Scenario: Persistence

- **WHEN** a recall is undone, redone and saved
- **THEN** the reopened project retains the resulting preset and control state

### Requirement: Csound completion, help and custom insertion

Blue SHALL extend scoped editor completion, show contextual help and offer saved snippet insertion without losing local undo.

#### Scenario: Help

- **WHEN** a focused Csound editor requests help for a visible declaration
- **THEN** the editor can show scoped signature information without applying the draft

#### Scenario: Insert

- **WHEN** the user selects a saved snippet for a current selection
- **THEN** only the active draft changes and local undo restores it

#### Scenario: Changed target

- **WHEN** the selected source or frame changed before insertion
- **THEN** a delayed reply leaves the replacement editor untouched

### Requirement: Explicit Csound editor evaluation

Blue SHALL handle explicit evaluation in Global Orchestra, Global Score and Blue Live code with selected text, line or contextual orchestra block semantics.

#### Scenario: Selection

- **WHEN** the editor has a nonblank selection and the project has a ready session
- **THEN** an explicit shortcut queues exactly that text with the correct language

#### Scenario: No selection

- **WHEN** the caret is in an orchestra definition or score event
- **THEN** the editor uses the matching block or current line

#### Scenario: Unavailable

- **WHEN** a session is stale or unavailable
- **THEN** the edit remains intact and the request cannot start a session or reach another project

### Requirement: Batch repair of missing project audio

Blue SHALL offer an explicit review of missing project audio and apply confirmed replacements together through project history.

#### Scenario: Repair

- **WHEN** a user confirms replacements for some missing paths
- **THEN** one reversible edit updates matching references without changing the others

#### Scenario: Dismiss

- **WHEN** a picker completes after the repair session ended
- **THEN** the project remains unchanged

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

### Requirement: AudioClip source boundaries and waveform inspection

Blue SHALL expose reversible source-range changes for Score Track clips and local waveform magnification.

#### Scenario: Bounded recording

- **WHEN** an author selects a valid interval
- **THEN** the source bounds and displayed timing match the selected excerpt after reload

#### Scenario: Local zoom

- **WHEN** a user changes waveform magnification
- **THEN** other timelines and project history are unaffected

#### Scenario: Rejected input

- **WHEN** a new bound is invalid
- **THEN** the existing excerpt survives unchanged

### Requirement: AudioClip calibration and duration entry

Blue SHALL allow direct BPM, beats and Original seconds entry on eligible Score Track recordings through typed document operations.

#### Scenario: Calibration

- **WHEN** a user supplies a positive source tempo
- **THEN** the current excerpt supplies the duration for beat calibration

#### Scenario: Reverse duration

- **WHEN** a reverse Original excerpt receives a shorter duration
- **THEN** the audible starting edge stays anchored

#### Scenario: Unavailable source

- **WHEN** a requested conversion needs missing recording metadata
- **THEN** the editor reports a failure without changing the clip

### Requirement: Cross-Track AudioClip placement

Blue SHALL support one undoable cross-Track AudioClip placement and preserve the authored excerpt and fades.

#### Scenario: Move

- **WHEN** a clip moves between eligible Score Tracks
- **THEN** the existing clip identity follows the new placement

#### Scenario: Undo

- **WHEN** the placement is undone
- **THEN** the original interleaving, routing and timing are restored

#### Scenario: Cancellation

- **WHEN** an invalid or stale gesture finishes
- **THEN** neither Track receives a partial edit

### Requirement: Batch Freeze artifact publication

Blue SHALL toggle eligible ScoreObjects together through the Score menu, staging all required new media before committing the project change.

#### Scenario: Mixed selection

- **WHEN** a selection contains sources and frozen objects
- **THEN** only the sources require new recordings

#### Scenario: Partial output

- **WHEN** one item completes before another fails
- **THEN** the batch releases its temporary recordings without publishing changes

#### Scenario: Retained audio

- **WHEN** a user undoes a completed operation
- **THEN** published recordings remain available for redo or a saved version

### Requirement: Configure MIDI import streams

Blue SHALL show stream settings for a selected MIDI file and open an independent unsaved project after validation and confirmation.

#### Scenario: Cancel

- **WHEN** the user cancels the dialog
- **THEN** no new project opens and no current project changes

#### Scenario: Confirm

- **WHEN** valid settings are confirmed
- **THEN** the new project contains the selected layered notes and tempo, ready for ordinary editing and undo

### Requirement: Focused performance input

Blue SHALL route Virtual Keyboard and managed hardware through an explicit direct or focused destination, declining unavailable targets.

#### Scenario: Focused assignment

- **WHEN** the selected instrument is admitted in the current run
- **THEN** play and release use the resolved target and original press

#### Scenario: No eligible target

- **WHEN** the selected target is unavailable
- **THEN** focus mode reports the limitation without sounding another instrument

### Requirement: Live Space authoring and Score clipboard

Blue SHALL support shared single-object clipboard actions and typed Live Space cell edits with fresh identities and reset trigger state.

#### Scenario: Paste

- **WHEN** a compatible object is pasted into a live cell
- **THEN** the copy has independent identity and starts disabled

#### Scenario: Cut

- **WHEN** the user cuts an occupied cell
- **THEN** one Undo restores the source and its bindings

### Requirement: Copy Live Space material to Clips

Blue SHALL allow a supported Blue Live object to be copied or cut and pasted into a Clips slot through the shared clipboard.

#### Scenario: Scene transfer

- **WHEN** a user copies a Live Space object and pastes on a slot
- **THEN** an independent one-shot clip is added and the Live Space object stays intact

#### Scenario: Stale selection

- **WHEN** the project or slot has changed since Paste was offered
- **THEN** the paste cannot overwrite the new contents

### Requirement: Visible pause and resume

Blue SHALL expose Pause and Resume in the primary transport for the supported shared owner.

#### Scenario: Pause

- **WHEN** the confirmed playing session pauses
- **THEN** the displayed action and frozen position reflect the native transport

#### Scenario: Ownership

- **WHEN** a callback refers to a previous run
- **THEN** it cannot change the new transport

### Requirement: Realtime output selection

Blue SHALL discover available drivers and output devices explicitly and persist a validated selection for future qualified project playback.

#### Scenario: Driver or device selection

- **WHEN** a user commits an eligible choice
- **THEN** a new supported playback request uses the exact selection and an existing run remains unchanged

#### Scenario: Unavailable device

- **WHEN** a saved choice is missing
- **THEN** the selection remains identifiable and cannot silently select a different device

### Requirement: Remember MIDI device choices

Blue SHALL keep eligibility separate from an explicit per-source startup preference and from the active connection. Discovery and reconnection SHALL be manual by default.

#### Scenario: Disabled input

- **WHEN** a user commits a disabled input
- **THEN** the active source releases any held notes and cannot reopen until enabled
- **AND** enabling it again does not imply startup consent

#### Scenario: Reconnect

- **WHEN** a saved input reappears after loss or failed discovery
- **THEN** the app requires a fresh connection decision

#### Scenario: Restore selected inputs once

- **WHEN** a user has saved startup choices and the first active visible MIDI Input pane qualifies with Project Audio ready after launch
- **THEN** Blue attempts a single fresh scan and opens only enabled selected sources with unique matching identity and unchanged name
- **AND** it reports missing, ambiguous or denied sources without retrying or opening an alternate source

#### Scenario: Invalidate pending restoration

- **WHEN** the originating frame, document, run or MIDI settings change before scan completion
- **THEN** the stale result cannot open an input or transfer to a different project

#### Scenario: Keep manual defaults

- **WHEN** preferences lack explicit startup choices or a package probe runs
- **THEN** no startup discovery or device connection takes place

#### Scenario: Choose manual discovery instead

- **WHEN** the user requests Rescan in Program Settings or Scan MIDI Inputs before automatic discovery
- **THEN** even failed discovery consumes startup for this launch across all windows without changing saved choices

#### Scenario: Protect source consent

- **WHEN** a preference device key repeats or the live selected source has no reliable label, changed label or ambiguous ID
- **THEN** Blue does not automatically open that device

### Requirement: Engine availability diagnostics

Blue SHALL report the configured Blue Engine and Csound availability from an explicit check without starting audio.

#### Scenario: Missing installation

- **WHEN** the selected executable or library cannot be used
- **THEN** the user sees a diagnostic identifying the missing prerequisite

#### Scenario: Successful check

- **WHEN** the configured installation reports compatible capabilities
- **THEN** settings display the outcome without opening an audio stream

### Requirement: Specialized standalone library fields

Blue SHALL edit detached script instruments, scripted SoundObjects, External and AudioFile text through validated standalone drafts, preserving independent identities and untouched data.

#### Scenario: Two similar resources

- **WHEN** two same-name user nodes have different drafts
- **THEN** editing or rejecting one preserves the other and the active project

#### Scenario: Script or media source

- **WHEN** a user changes text on an eligible resource
- **THEN** the saved fields survive reload without running scripts or opening the authored file

### Requirement: Shared library exchange and recovery checks

Blue SHALL preserve the shared Electron SQLite contract across supported resource edits and XML exchange and refuse recovery during active use.

#### Scenario: Concurrent users

- **WHEN** an Electron peer or the native GPUI library client is writing a library
- **THEN** another client cannot reset the underlying store and a stale save cannot discard the write

#### Scenario: Exchange

- **WHEN** a user exports supported resources through either client
- **THEN** the equivalent XML contains the same payloads and can be read by the other client

### Requirement: Code repository XML exchange and recovery

Blue SHALL support explicit XML import and export of saved code with revision checks and recoverable conflict diagnostics.

#### Scenario: Stale import

- **WHEN** the repository changes during selection or confirmation
- **THEN** the stale replacement cannot overwrite the newer tree

#### Scenario: Export

- **WHEN** a user chooses a new XML path
- **THEN** saved content is exported without changing the repository

### Requirement: Selected code capture and project insertion

Blue SHALL capture selected code into a detached snippet draft and insert saved snippets in eligible project code editors.

#### Scenario: Selected code

- **WHEN** an eligible selection is captured
- **THEN** its exact text seeds an unsaved draft and source content stays intact

#### Scenario: Changed destination

- **WHEN** the selected code, project or editor changes before insertion
- **THEN** the stale operation cannot replace the new selection

### Requirement: Blue Share account lifetime and result isolation

Blue SHALL retire abandoned sign-in attempts without losing accepted writes or reconciliation data, and isolate private results by account identity and session.

#### Scenario: Abandoned login

- **WHEN** a sign-in outlives its originating dialog
- **THEN** its result cannot authenticate the next dialog

#### Scenario: Account replacement

- **WHEN** a different user or a new session begins
- **THEN** private state from the prior account cannot populate the new view

#### Scenario: Unconfirmed publication

- **WHEN** the account closes before the receipt is known
- **THEN** the operation is not retried automatically and the correct account can reconcile

### Requirement: Restart local OSC without losing a running listener

Blue SHALL allow explicit restart of the active all-IPv4 OSC listener from Settings and keep the old service on replacement failure.

#### Scenario: Bind failure

- **WHEN** the new listener cannot bind
- **THEN** the original continues listening and the user sees a diagnostic

#### Scenario: Restart

- **WHEN** a listener is restarted successfully
- **THEN** Blue discards pending decoded commands and bounds the drain of unread datagrams without guaranteeing which side of the restart a packet in flight will reach

### Requirement: Playback and project commands across desktop frames

Blue SHALL route playback, loop and project close commands through the owning project and scope marker shortcuts to Score focus.

#### Scenario: Transport

- **WHEN** F9 reaches a project with active playback
- **THEN** the command follows the transport state without starting a competing run

#### Scenario: Project close

- **WHEN** the project shortcut is pressed from a floating frame
- **THEN** the owning project handles dirty changes and cancellation

#### Scenario: Editing

- **WHEN** brackets are typed outside focused Score
- **THEN** the Score markers stay unchanged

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

### Requirement: FTable clipboard conversion across dialog reopen

Blue SHALL normalize pasted line endings and an initial BOM, and retain editable input and output for the lifetime of the owning workbench.

#### Scenario: Multiple rows

- **WHEN** a paste contains a leading BOM and mixed line endings
- **THEN** each valid f statement is converted in order

#### Scenario: Error

- **WHEN** a row is malformed
- **THEN** the error refers to the correct row and the prior output remains editable

#### Scenario: Lifetime

- **WHEN** the dialog is reopened in its project
- **THEN** both fields retain their contents while another project remains independent

### Requirement: Library instrument transfer through disk rendering

Blue SHALL verify a disposable Unified Libraries GenericInstrument through project transfer, project history, save and reopen, CSD and offline rendering.

#### Scenario: Transfer

- **WHEN** a saved library instrument is copied into the project arrangement
- **THEN** the user can undo and redo the transfer and reopen the saved project with the same instrument

#### Scenario: Audio

- **WHEN** the reopened fixture is rendered to disk
- **THEN** a real WAV has the expected format, duration, pitches and silent intervals

### Requirement: Structured BlueSynthBuilder library round trip

Blue SHALL verify transferring two same-name copies of a disposable Unified Libraries `BlueSynthBuilder` instrument with nested groups, nested presets and embedded UDOs through independent editing, recovery, cross-app reopen and offline rendering.

#### Scenario: Independent copies and identities

- **WHEN** two same-name copies of a structured `BlueSynthBuilder` library item are pasted into a project and Copy 1 recalls a nested preset and modifies its embedded UDO
- **THEN** Copy 1 and Copy 2 retain distinct persistent widget and parameter IDs and distinct document-local runtime keys, Copy 2 and the SQLite library original remain unchanged, and undo/redo restores clean savepoints

#### Scenario: Interrupted transfer and recovery

- **WHEN** a library transfer is reserved, interrupted by failure or store reset, or followed by a stale Orchestra context menu
- **THEN** paste stays disabled without falling back to older clipboard content, project state and history remain unchanged, and a subsequent valid transfer succeeds

#### Scenario: Late successful copy after reopening the store

- **WHEN** a successful copy or prefetch completes after the library store has reset or been retired
- **THEN** the result is discarded even if the new library uses the same store revision and the clipboard reservation still matches
- **AND** navigation within the same store session does not invalidate a pending copy

#### Scenario: Cross-app reopen and offline PCM

- **WHEN** live TypeScript reads and re-saves a Rust-canonical two-copy project and Rust compiles the exact re-saved bytes
- **THEN** each instrument keeps its compiled bindings, UDO behavior and score timing in both generation profiles
- **AND** the Electron-side reload can recall contrasting nested presets without changing the sibling

#### Scenario: GPUI reopen and offline PCM

- **WHEN** the separate desktop two-copy project is reopened in GPUI after clearing the clipboard and rendered to disk
- **THEN** persistent IDs survive with fresh runtime keys, CSD matches before and after reopen, and the 32 kHz stereo PCM16 WAV distinguishes Copy 1 (900 Hz, higher peak), Copy 2 (440 Hz, lower peak) and silence windows while leaving project and library bytes unchanged

### Requirement: Fresh Score and dock defaults match Electron

Opening an editable project with no saved layout SHALL display `Score` (active) and `Project Properties` in the center dock, place `Mixer` then `Output` on the collapsed bottom rail when no `GenericScore` is selected (even when `mixer.enabled` is false), preserve the high-zoom vertical dock budget without adding an extra bottom rail under an auto-opened `Score Object Editor`, and omit the redundant group banner above a single root `PolyObject` named `"Score"` with no note processors attached.

#### Scenario: Fresh editable project with default Score and disabled Mixer

- **WHEN** `rust/fixtures/scheduled-piano-roll.blue` opens with no saved layout at `1200×768 / 100%`, `900×650 / 120%`, or `1200×768 / 150%` (display scale 2)
- **THEN** `Score` is active alongside `Project Properties`, no right dock or rail is shown, the bottom rail shows `Mixer` then `Output`, the `Piano` layer sits directly below the primary ruler with row height `22 * scale` px and beat spacing `100 * scale` px/beat, and the transport wraps cleanly with centered time cards and visible `All Notes Off`

#### Scenario: Group banner remains visible when note processors are present

- **WHEN** a single root `PolyObject` named `"Score"` has attached note processors
- **THEN** the group banner remains rendered so the group note processor control stays reachable

### Requirement: Collapsed rail and slideout labels match Electron

Rail buttons and slideout headers SHALL display Electron's `auxiliaryRailLabel` text while preserving full panel titles for tooltips, accessibility labels, and `blue-rail-{title}` selectors. Minimized side buttons SHALL rotate each label as one readable line, top to bottom on the left and bottom to top on the right. Bottom buttons and slideout headers SHALL remain horizontal.

#### Scenario: Minimized panel rail labels match Electron

- **WHEN** panels such as `Score Object Editor` or `Score Object Properties` are minimized to the bottom rail or opened as a slideout
- **THEN** the visible rail button and slideout header display Electron's `auxiliaryRailLabel` (`"Score Editor"`, `"Properties"`, etc.) while tooltips, accessibility labels, and `blue-rail-{title}` selectors preserve the full panel title

#### Scenario: Minimize groups on both sides

- **WHEN** groups containing several panels are minimized on the left and right
- **THEN** each side shows an upright restore action followed by ordered, vertically elongated buttons sized for the rotated labels, including Properties and Output without extra abbreviations
- **AND** the entire visible button responds as one target with matching hover, focus and active bounds

#### Scenario: Reach the last panel at high zoom

- **WHEN** a short window or increased application zoom leaves insufficient height for all side buttons
- **THEN** each side scrolls vertically to every button without shrinking or overlapping labels, and clipped portions cannot intercept input outside the rail
- **AND** selecting the last button opens that panel’s slideout without changing the other rail’s scroll position

#### Scenario: Keyboard traversal with overflow

- **WHEN** the composer tabs to a previously offscreen button on either side, including after a zoom change
- **THEN** scroll it into view with visible focus and reveal its panel with Enter or Space

#### Scenario: Restore and move a minimized panel

- **WHEN** a user reveals, dismisses, pins or restores a panel, moves it to another edge and minimizes it again
- **THEN** the same panel uses its destination’s orientation and hit area without duplicated panes or stale targets
- **AND** Reset Windows restores the normal layout with no leftover rotated labels

### Requirement: Saved layout migration remains independent and atomic

Saved v1 workbench layouts without `MixerTopComponent`, layouts containing `[Mixer, Output]`, and layouts referencing retired panels (`ProjectDetails`, `Syntax`) SHALL restore cleanly without losing valid docks, rails, closed origins, floating frames, or project history. Invalid or unsupported-version layout envelopes SHALL be rejected atomically in favor of defaults, and `ResetLayout` SHALL restore fresh defaults without discarding unsaved project edits.

#### Scenario: Legacy v1 layout without MixerTopComponent restores cleanly

- **WHEN** a valid v1 saved project layout omitting `MixerTopComponent` is loaded
- **THEN** surviving docks, rails, closed origins, and floating frames restore without falling back to defaults and `ShowMixer` still opens the Mixer panel

#### Scenario: ResetLayout restores defaults while preserving unsaved edits

- **WHEN** `ResetLayout` runs on an editable project containing unsaved edits and customized docks
- **THEN** the workbench returns to fresh defaults (`Score` active with `Project Properties`, `[Mixer, Output]` on the bottom rail when no phrase is selected) while unsaved project edits and history remain intact

### Requirement: JMask table graph editing

The JMask editor SHALL let the composer preview and edit points in the selected table alongside numeric fields, with transactional publication through project history.

#### Scenario: Graph gesture

- **WHEN** the composer drags a point in a JMask table and releases in its owning edit scope
- **THEN** the desktop publishes one final position as an undoable edit and preserves endpoint times and point order

#### Scenario: Cancelled or stale gesture

- **WHEN** the composer cancels a graph gesture or its owning edit scope changes
- **THEN** the gesture contributes no authored edit, while prior draft changes remain available

### Requirement: Single Score Object export

Blue SHALL export a supported single selected Score Object to standalone XML through a scoped destination prompt. Before offering a destination it SHALL check that the authored starts, durations and repeat points of the placement and its stored descendants resolve to the same beats in the project and the standalone reader.

#### Scenario: Scoped operation and verification

- **WHEN** one eligible Score Object is selected and its export destination is confirmed
- **THEN** Blue publishes standalone XML for that placement without mutating project history, replacing an existing file or applying a stale reply

#### Scenario: Standalone timing would change

- **WHEN** any authored placement coordinate is invalid in standalone timing or resolves to a different beat, including within a nested PolyObject
- **THEN** Blue explains the timing conflict before choosing a file, writes nothing and retains the selection, authored data and history

#### Scenario: Meter differs but authored timing agrees

- **WHEN** every placement resolves identically despite different project and standalone meters
- **THEN** export retains the authored units without conversion

### Requirement: Detached BlueX7 library metadata

Blue SHALL expose a detached BlueX7 library voice name and comments while preserving its instrument payload.

#### Scenario: Scoped operation and verification

- **WHEN** a composer edits metadata on a BlueX7 copy in the library
- **THEN** saving and reloading retain all voice settings outside the changed fields, and switching to a separate same-name item keeps drafts independent

### Requirement: Repair of stored audio and source ruler units

Blue SHALL repair Frozen and project-library audio through the existing scoped batch and offer a calibrated source-beat waveform ruler.

#### Scenario: Scoped operation and verification

- **WHEN** a user relinks stored audio in a saved project or selects Beats on the waveform of a calibrated clip
- **THEN** the repair preserves object identities, timing and canonical reopen and the ruler changes display units without modifying the project

#### Scenario: Trim a bounded source excerpt

- **WHEN** a user drags an In or Out edge of an explicitly bounded Track clip waveform
- **THEN** release while the project and editor scope remain current commits one undoable source range rounded to the source sample grid
- **AND** cancellation leaves the original source range and project history intact

### Requirement: AudioClip waveform framing and detail

Blue SHALL show the authored waveform viewport at nominal zoom and retain access to the observed source recording.

#### Scenario: Inspect an explicitly bounded Track excerpt

- **WHEN** a composer opens an excerpt with an authored audio duration or a legacy excerpt end
- **THEN** the initial waveform uses the correct nominal range and draws source peaks with a ruler sized for the available viewport
- **AND** zooming out can reveal the rest of the verified recording without a project edit

#### Scenario: Inspect a short recording

- **WHEN** the complete WAV fits the bounded waveform scan
- **THEN** the waveform retains local extrema at an increased peak density and reduces them to a bounded number of visible draw columns

### Requirement: Parked live input for incompatible Scores

On explicit Power, the desktop SHALL offer managed live input for a supported project orchestra when the Score cannot join its shared scheduler.

#### Scenario: Powered orchestra without Score

- **WHEN** Power is requested and the project needs ordinary Score playback
- **THEN** the compatible live graph starts with the enabled instruments and helpers, the Score and Clips remain stopped, and installed numeric targets can receive input

#### Scenario: Failed live graph preparation

- **WHEN** the fallback graph cannot be compiled or the engine cannot admit it
- **THEN** the desktop reports the failure and does not expose ready input

#### Scenario: Play after an idle session

- **WHEN** the user plays a Virtual Keyboard note after the project's finite render tail has elapsed
- **THEN** the powered mixer and always-on helpers still process the note

#### Scenario: Overlapping numeric MIDI notes

- **WHEN** the user holds two different keys on the same numeric instrument
- **THEN** the two notes have distinct Csound identities and releasing either key leaves the other voice active

### Requirement: Live controls and mixer gates on powered live-only audio

When Project Audio is powered in live-only fallback mode, the desktop SHALL reconcile supported manual control edits, mixer send amounts, pointer drag previews, and mixer/track mute and solo gate edits on the active engine session without stopping Project Audio or releasing held MIDI input.

#### Scenario: Live BSB and mixer edits while holding a note

- **WHEN** Project Audio is powered in live-only mode and the user holds a Virtual Keyboard note while changing a BSB control, mixer fader, or mute/solo gate
- **THEN** the updated control or gate value reaches the running engine on the same session, Project Audio stays active, and the held note continues until released

#### Scenario: Pointer drag preview on powered live-only audio

- **WHEN** the user drags a writable BSB or mixer control while live-only Project Audio is ready
- **THEN** transient previews apply live and canceling restores the committed value without adding a restart

#### Scenario: Automated parameter isolation

- **WHEN** a project contains an unrelated automated parameter (including with tempo ramps)
- **THEN** live-only Project Audio still powers on, keeps the automated parameter manual-locked, and allows editing non-automated parameters

### Requirement: Named Orchestra and Track instruments on powered live-only audio

When Project Audio is powered in live-only mode, the desktop SHALL compile enabled Track instruments and named Orchestra assignments with nonempty bodies into the active graph and route Focused Target input (Virtual Keyboard and physical MIDI) to them while keeping Direct Channel restricted to authored numeric Orchestra IDs `1..=16`.

#### Scenario: Focused named Orchestra instrument

- **WHEN** Project Audio is powered in live-only mode and the user focuses an enabled named Orchestra assignment with a nonempty body
- **THEN** Virtual Keyboard and physical MIDI notes address the named instrument and release cleanly

#### Scenario: Focused Track instrument

- **WHEN** Project Audio is powered in live-only mode and the user focuses an enabled Track instrument with a nonempty body
- **THEN** Virtual Keyboard and physical MIDI notes address its runtime instrument ID, release cleanly, and Direct Channel routing does not expose the synthetic Track ID

#### Scenario: Empty-body targets excluded

- **WHEN** an enabled Orchestra or Track instrument has no body and no BlueX7 voice
- **THEN** it is excluded from the advertised live-only input target catalog

### Requirement: Audio-mode Track creation in Score Manager and Clips

The desktop workbench SHALL allow creating Track groups and Track layers in Audio-mode projects from Score Manager and Clips, immediately synchronizing the Timeline, Mixer, and undo/redo history.

#### Scenario: Create Track group and layer from Score Manager in Audio mode

- **WHEN** a composer opens Score Manager on an Audio-mode project and adds a Track Layer Group or adds a Track Layer to an existing Track group
- **THEN** the new Track appears in the Score timeline with `LayerMuteSoloAuthority::Audio` (when the mixer is enabled) and a corresponding strip appears in the Mixer snapshot
- **AND** Undo removes both the Track and its linked Mixer strip and Redo restores both with stable identities

#### Scenario: Create Track layer from Clips in Audio mode

- **WHEN** a composer clicks `Add Track Layer` in Clips on an Audio-mode project
- **THEN** the new Track layer and its linked Mixer channel are created atomically in one history entry
- **AND** Undo and Redo cleanly remove and restore both

### Requirement: AudioClip waveform fade handles, overlays, and slip drag

The lower AudioClip waveform editor SHALL display fade-in and fade-out overlays and top-band drag handles respecting clip polarity and speed scaling, plus an interior passage slip drag, all committing through project history on release.

#### Scenario: Fade-in and fade-out drag with clamping and reverse polarity

- **WHEN** a composer drags a fade handle inside the top 16 px band of a bounded AudioClip waveform
- **THEN** the preview updates smoothly, clamps against `fade_duration - other_fade`, respects `reverse` edge polarity and `outputSecondsPerSourceSecond`, cancels on `Escape` or focus loss, and commits one undoable `AudioClipEdit::FadeIn` or `FadeOut` on release

#### Scenario: Passage slip drag preserves excerpt duration

- **WHEN** a composer drags the interior of a bounded AudioClip passage strictly inside the source edge handles
- **THEN** the excerpt translates across the recording in sample-frame steps preserving `end - start`, clamps to `0..=duration`, cancels on `Escape`, and commits one undoable `AudioClipEdit::SetSourceRange` on release

#### Scenario: Source edge trim handles remain accessible below the fade strip

- **WHEN** a composer drags the left or right passage boundary below the top 16 px fade strip
- **THEN** the existing sample-frame-aligned `In` and `Out` trim handles operate unchanged

### Requirement: AudioFile copy-on-import with collision handling

When `copyToMediaFileOnImport` is enabled on a saved project with an authorized audio root, browsing for an `AudioFile` SoundObject SHALL copy the selected WAV into the project media folder, reuse identical files, suffix colliding names, and clean up cancelled or rejected staging.

#### Scenario: Copy, reuse, collision suffix, and cancel safety

- **WHEN** a composer browses an external WAV for an `AudioFile` SoundObject with `copyToMediaFileOnImport` enabled
- **THEN** the first import copies the WAV and stores a relative path, a duplicate-byte import reuses the existing file, a different-byte collision allocates a suffixed filename (`-001.wav`), and a stale/cancelled browse or failed commit leaves no stray temp or unadopted file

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
- **THEN** apply the same already-open and destination checks as File Open. A newly opened editable project moves to the top. A stale or invalid project without a recoverable backup shows an alert without opening a broken window or altering the list

#### Scenario: Clearing recent projects and persistence failure

- **WHEN** a user invokes `Clear Recent`
- **THEN** the list clears, persists as empty, and updates open `Welcome` windows and `File → Recent Projects` back to `No Recent Projects`; if persistence fails, the previous confirmed list is restored and an error alert is shown

#### Scenario: Concurrent menu synchronization

- **WHEN** another window records, forgets, or clears a recent project
- **THEN** both the application menu `Recent Projects` submenu and the non-macOS `File` dropdown reflect the updated list without disturbing `PlaybackChecks`

### Requirement: Automatic missing-audio asset discovery on project open

Opening a saved editable project with an authorized `audio_root` SHALL scan its repairable audio references in the background and open `Locate Missing Audio Files` pre-populated only when at least one reference is unresolved.

#### Scenario: Missing audio triggers pre-populated dialog

- **WHEN** a saved editable project with an authorized `audio_root` opens and one or more repairable audio references are missing on disk
- **THEN** `Locate Missing Audio Files` opens automatically with those unresolved paths without requiring `Tools → Missing Audio Assets…`, and relinking commits a single undoable history step

#### Scenario: Healthy, unauthorized, or read-only project stays silent

- **WHEN** a project opens with all audio references present, no repairable references, no `audio_root`, or in read-only mode
- **THEN** no missing-audio dialog opens automatically

#### Scenario: Stale or superseded discovery is cancelled

- **WHEN** the project revision changes, the window closes or replaces its root, a manual repair opens, or another modal opens before the background scan finishes
- **THEN** the discovery scan is cancelled or ignored and no stale dialog appears

### Requirement: Ordinary playback pause and resume controls

The workbench transport SHALL expose Pause and Resume controls for active `Stock`, `Scheduled`, and `TrackMedia` RuntimeScore runs while leaving non-RuntimeScore passes without a pause control.

#### Scenario: Pause and resume ordinary playback

- **WHEN** ordinary `Stock`, `Scheduled`, or `TrackMedia` playback is active
- **THEN** `runtime_pause_control` returns `RuntimePauseOwner::Ordinary`, Pause freezes the displayed position, Resume continues playback, and Stop exits cleanly from either state

#### Scenario: Non-RuntimeScore run omits pause control

- **WHEN** playback runs through a raw `START_QUALIFIED` or CLI fallback pass
- **THEN** `runtime_pause_control` returns `None`

### Requirement: Shared in-engine ScoreObject audition

When powered Project Audio runs on a session advertising `runtime-score-shared-audition-v1`, auditioning an eligible non-`AudioClip` selection SHALL play in-engine without prompting or tearing down Project Audio, and otherwise fall back to separate rendering.

#### Scenario: Eligible selection auditions in-engine

- **WHEN** Project Audio is active with `supports_shared_audition` and the selected ScoreObjects compile to a compatible `PreparedScheduledScore`
- **THEN** `LauncherCommand::Audition` plays in-engine without showing the yield dialog, and Stop sends `LauncherCommand::StopAudition` while keeping Project Audio powered

#### Scenario: Ineligible selection falls back safely

- **WHEN** the engine lacks `runtime-score-shared-audition-v1`, runs live-only input, the selection includes an `AudioClip`, or the compiled score is incompatible with the live session
- **THEN** audition falls back to the existing yield confirmation and separate-render workflow

#### Scenario: Launcher pause is unavailable during audition

- **WHEN** a shared audition owns Project Audio transport
- **THEN** `runtime_pause_control` does not offer Pause/Resume until the audition ends

### Requirement: Routed Send amount preview

On a routed live mixer session, dragging a Send amount SHALL be heard before commit through `MIXER_ROUTING_CONTROL`, while gates and Send toggles remain ordering barriers for routing revisions.

#### Scenario: Preview then commit

- **WHEN** a Send amount is previewed and then committed
- **THEN** preview control writes precede the committed routing revision and the committed graph carries the final amount

#### Scenario: Preview cannot overtake a barrier

- **WHEN** a mute or Send toggle is queued or unconfirmed
- **THEN** no preview control write is delivered until that barrier is confirmed

#### Scenario: Refused preview

- **WHEN** the engine refuses any preview control write, including one after earlier writes of the same gesture were accepted
- **THEN** the preview ends with a notice, history is unchanged and every previewed Send returns to its committed amount

#### Scenario: Refused restore

- **WHEN** the engine keeps refusing to restore a previewed Send
- **THEN** Blue stops retrying after a fixed limit and tells the user that the sounding amount can differ until the next Play

#### Scenario: Superseded revision

- **WHEN** the engine applies a routing revision that a newer edit has already superseded
- **THEN** later previews and restores start from the amounts of the applied revision

#### Scenario: First drag after Play

- **WHEN** the user drags a routed Send as the first mixer action of a pass
- **THEN** the preview is heard without an earlier mixer commit, also after an edit made while the engine was starting

### Requirement: Disk Render output settings

Program Settings SHALL persist file format, sample format, peak, dither, header rewrite, message level, display, advanced option and Render and Open command values outside project files, and SHALL refuse unsupported combinations without losing the draft.

#### Scenario: Apply and restart

- **WHEN** a user applies valid Disk Render output settings and restarts Blue
- **THEN** the saved values return and later renders use them

#### Scenario: Older profile

- **WHEN** Blue opens a profile saved before these settings existed
- **THEN** existing values load and the new settings use Electron's defaults

#### Scenario: Unsupported combination

- **WHEN** a user applies a sample format that the enabled file format cannot store
- **THEN** Settings names the conflict, keeps the draft and leaves the saved profile unchanged

#### Scenario: New project defaults

- **WHEN** a user changes the message levels or advanced options and creates a project
- **THEN** the new project starts with those values and open projects are unchanged

### Requirement: Render and Open command

Render to Disk and Open SHALL run only the command configured in Program Settings, without a shell and with `$outfile` replaced by the published path. It SHALL reveal the file when no command is configured.

#### Scenario: Configured command

- **WHEN** a render started by Render to Disk and Open is published and a command is configured
- **THEN** the program starts once with the published path as a single argument, including when it contains spaces

#### Scenario: Launch failure

- **WHEN** the program cannot start or exits with an error while the render dialog is open
- **THEN** the dialog reports the failure and the completed file remains

#### Scenario: No launch

- **WHEN** the render fails, is cancelled or was started by another render command
- **THEN** no external program starts

#### Scenario: Project content

- **WHEN** a project file contains command text
- **THEN** that text never supplies or changes the external program

### Requirement: Mixer meters for each playback writer

The workbench SHALL show run-scoped mixer meters whenever metering is requested. Powered Project Audio and shared Scheduled and Track audio Scores SHALL read them from their shared session. Every other metered Score SHALL keep the ordinary meter windows.

#### Scenario: Metered Score uses the writer that owns its mixer

- **WHEN** the user enables meters and plays a Score whose mixer gates require the ordinary writer
- **THEN** playback uses the ordinary writer with its own meter layout and the Mixer panel shows readings for the active pass

#### Scenario: Metered powered Project Audio

- **WHEN** Project Audio is powered with meters enabled
- **THEN** the shared session supplies the readings without the ordinary meter manifest

#### Scenario: Project Audio edit keeps meters

- **WHEN** a Blue Live or MIDI Input edit advances the document of a running powered session without changing its mixer
- **THEN** the Mixer panel keeps showing that session's readings

#### Scenario: Stop, Park and replay

- **WHEN** a session stops rendering through Stop, Park, completion or teardown
- **THEN** meters clear to Idle, a later Play binds a new pass, and no reading from the retired pass reappears

#### Scenario: Powered session after a Score

- **WHEN** a Score parks or completes while Project Audio stays powered
- **THEN** meters stay active for the live render under a new pass that shows no reading from the Score

#### Scenario: Live Orchestra has no mixer meters

- **WHEN** a Scheduled session admits a live Orchestra with its Mixer disabled
- **THEN** no meter layout is configured and the metering request does not prevent instrument replacement

#### Scenario: Live Orchestra with a direct stereo strip

- **WHEN** a scheduled GenericInstrument uses a qualified direct stereo Mixer strip without meters
- **THEN** the Mixer follows the private voice bank and the desktop retains the unmetered writer for fader and gate edits
- **AND** an enabled meter layout uses the metered Score route instead of claiming live replacement

#### Scenario: Engine publishes no meter frame

- **WHEN** the running engine publishes no meter frame for the session
- **THEN** the panel reports metering unavailable, presents no fabricated samples and playback continues

#### Scenario: Metered shared Score

- **WHEN** the user enables meters and plays an eligible Scheduled or Track audio Score with an enabled mixer
- **THEN** the shared session plays it and supplies the readings for the active pass

### Requirement: Mixer and instrument control on shared Scores

The desktop SHALL deliver manual mixer and instrument values and mute and solo gates to an eligible shared Scheduled or Track audio Score in committed order, with the same preview, undo and failure behavior as ordinary playback.

#### Scenario: Fader and gate edits

- **WHEN** the user changes a level, pan, instrument knob, mute or solo during shared playback
- **THEN** the change is heard without restarting playback and undo and redo are heard the same way

#### Scenario: Cancelled preview

- **WHEN** the user cancels a drag during shared playback
- **THEN** the committed value sounds again

#### Scenario: Note move after a control edit

- **WHEN** a note is moved after a level, knob or gate changed in the same shared pass
- **THEN** the move is published and the changed level or gate keeps sounding

#### Scenario: Edit while paused

- **WHEN** the user changes a control while the shared Score is paused
- **THEN** the committed value sounds after Resume

#### Scenario: Unsupported project

- **WHEN** a Score has automation, private controls, looping, a mixer outside the shared profile or a Track audio mixer that accepts live effect inserts and routing
- **THEN** playback keeps the ordinary writer and its existing live edits

#### Scenario: Unconfirmed write

- **WHEN** the engine cannot confirm a control or gate write
- **THEN** the affected pass stops with a notice to play again. A committed edit stays in history and a preview cannot become a durable edit through failure

### Requirement: Dropdown Items and Lines editors

The BSB property sheet SHALL offer Electron's Dropdown Items and Lines editors wherever the interface can be designed.

#### Scenario: Edit in the property sheet

- **WHEN** a dropdown or Line Object is selected in Edit Mode
- **THEN** its entries appear below its properties with add, edit, reorder and remove controls, and each committed change is one undo step

#### Scenario: Draft settlement

- **WHEN** a name or value is being typed and the author selects another widget, presses Escape, undoes or closes the window
- **THEN** the draft settles by the same rules as the other property fields

#### Scenario: Invalid entry

- **WHEN** an author enters a duplicate line name, an invalid range or an entry that is still referenced
- **THEN** the sheet explains the problem and keeps the previous value

### Requirement: Live BlueX7 editing

Editing BlueX7 voice values during a compatible performance SHALL be heard without restarting playback.

#### Scenario: Sounding and later notes

- **WHEN** a voice value changes during playback
- **THEN** output level, feedback, modulation depth and operator enables affect sounding notes and the other values affect the next note

#### Scenario: Repeated edits on one held note

- **WHEN** output level, feedback, modulation depth or an operator enable changes several times while a note is held
- **THEN** each change is heard relative to the one before it and lasts until the next change

#### Scenario: Whole voice

- **WHEN** the author imports or resets a compatible enabled voice during playback without replacing custom post-processing code
- **THEN** the complete voice reaches the engine as one change

#### Scenario: Automated control

- **WHEN** automation owns a BlueX7 control
- **THEN** manual editing stays refused and the automation continues

#### Scenario: Text edit

- **WHEN** an edit, reset or import changes BlueX7 post-processing code during playback
- **THEN** a healthy pass continues and a notice explains that the compiled change waits for the next Play

### Requirement: Live Machine controls and automation

Editing a Machine control or its private automation during playback SHALL be heard on every sounding placement of that Machine without stopping playback. A value that cannot reach the pass MUST stay in the project with a notice.

#### Scenario: Turn a knob on a held note

- **WHEN** a user turns a Machine knob several times while its note is held
- **THEN** each value is heard, and undo, redo and preset recall are heard the same way

#### Scenario: Several placements

- **WHEN** the edited Machine sounds through linked placements while an independent copy also sounds
- **THEN** all linked placements change and the copy does not

The desktop can play linked Instances only of a Both Machine and edits their source as a structural change, so this is verified on the engine plan.

#### Scenario: Edit Machine code or layout

- **WHEN** a user edits a Machine's code, widget layout or output mode during playback
- **THEN** playback continues with the code it was given, the edit is saved and a notice says that it is heard on the next Play

#### Scenario: Remove automation

- **WHEN** a user removes or disables a Machine curve during playback
- **THEN** the knob's value sounds at once and turning the knob is heard

#### Scenario: Add or edit automation

- **WHEN** a user adds or edits a Machine curve during playback
- **THEN** each sounding placement follows the new curve from its own current phase

#### Scenario: Placement added after Play started

- **WHEN** a user edits a Machine whose placement is not part of the running pass
- **THEN** playback continues, the edit is saved and a notice says that it is heard on the next Play

### Requirement: Sound Automation background lines and cursor

The Sound Automation editor SHALL draw every other enabled line behind the selected line and show the playback position of its placement.

#### Scenario: Several enabled lines

- **WHEN** a Machine has three enabled lines and one is selected
- **THEN** the other two are visible behind it and pointer gestures edit only the selected line

#### Scenario: Playing placement

- **WHEN** the placement sounds
- **THEN** a cursor moves across the plot at the placement's phase

#### Scenario: No position

- **WHEN** playback is stopped, or the placement is nested or outside the playback position
- **THEN** no cursor is shown

### Requirement: Apply to Audio in the Machine editor

The Machine editor SHALL offer Apply to Audio for Audio and Both Machines and show whether the running pass has the current instrument.

#### Scenario: Pending and applied

- **WHEN** a user edits the code of a Machine in the running pass and presses Apply to Audio
- **THEN** the editor shows that changes are pending, then that the instrument was applied

#### Scenario: Failure

- **WHEN** the replacement is rejected
- **THEN** the editor shows the reason and how to recover, and the message can be dismissed and shown again

#### Scenario: Nothing to apply to

- **WHEN** playback is stopped or the pass does not contain the Machine
- **THEN** the button is disabled and its title says why

#### Scenario: Compare a visible draft to the running Machine

- **WHEN** the composer edits Instrument, Always On, Global Orc or Global Sco during an eligible pass
- **THEN** the editor SHALL show Modified for source different from the confirmed instrument, independent of the project savepoint, and clear the indication on returning to that source
- **AND** observing a draft MUST NOT execute code, request permissions, submit a replacement or change history
- **AND** comments, Score generation text and immediate channel values alone do not mark the instrument modified

#### Scenario: Continue editing while an earlier replacement is pending

- **WHEN** a source shows Applying and the composer types another version
- **THEN** the new version shows Modified and another submission is blocked until the earlier request resolves or the pass ends
- **AND** the earlier receipt cannot confirm, reject or submit the new version

#### Scenario: Identify the affected version

- **WHEN** the submitted version fails or requires restarting playback
- **THEN** the matching visible source shows Failed or Next Play with its reason and dismissing the reason preserves the indication
- **AND** a stale compilation result cannot label another revision, placement or playback pass

#### Scenario: Retire a run during Machine compilation

- **WHEN** a running Machine Apply compilation outlasts the playback run because the run finishes, fails or is stopped
- **THEN** Player SHALL signal cancellation to every pending Machine compilation for that run on retirement without waiting for a host response
- **AND** a late reply MUST NOT affect another run, including a new Apply for the same placement and revision
- **AND** the playback outcome SHALL remain the outcome of the retired run

### Requirement: Live controls during Clips playback

Compatible instrument and mixer controls SHALL act on a healthy Clips performance without ending it. Loss of trusted state MUST retire that performance without discarding the edit.

#### Scenario: Turn a knob on a looping clip

- **WHEN** a user turns an instrument knob or a fader while a clip loops
- **THEN** the change is heard, and undo and redo are heard the same way

#### Scenario: Launch after an edit

- **WHEN** another clip or scene is launched after a control edit
- **THEN** it starts with the edited value

#### Scenario: Undeliverable value

- **WHEN** a control edit cannot reach an otherwise healthy session
- **THEN** playback continues, the edit is saved and a notice says that it is heard on the next Play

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
- **THEN** Blue uses the same already-open and destination checks as File Open without inheriting script or audio grants or losing unresolved edits

### Requirement: Script permission prompt

Blue SHALL ask before a user action first runs a project's scripts, say what they can do, and offer Don't Allow, Allow Once and Always Allow for This Project.

#### Scenario: Play a project with scripts

- **WHEN** a user presses Play in a project with a Python object that was not allowed
- **THEN** Blue asks, and after Allow Once the project plays without another action

#### Scenario: A clip alone has scripts

- **WHEN** a user presses Play and only a clip needs a script that was not allowed
- **THEN** the Score plays without a prompt, and launching the clip when nothing is playing asks

#### Scenario: Project Audio without scripts

- **WHEN** a user turns on Project Audio and chooses Don't Allow, or OSC turns it on
- **THEN** it starts with input, and the scripts do not run

#### Scenario: Launch a clip that Project Audio left out

- **WHEN** Project Audio runs without clips for want of a permission or the Java helper and a user launches a clip
- **THEN** a message gives that reason and says to turn Project Audio off and on, no prompt opens and the input keeps running

#### Scenario: Don't Allow

- **WHEN** the user chooses Don't Allow or presses Escape
- **THEN** nothing runs, a message names the script and the next Play asks again

#### Scenario: Playback continues

- **WHEN** the prompt opens while the project plays
- **THEN** playback continues whatever the answer is

### Requirement: Remembered script permission

Blue SHALL remember Always Allow only for the same project file with the same scripts and let the user withdraw it.

#### Scenario: Reopen the project

- **WHEN** a user reopens an always-allowed project whose scripts did not change outside Blue
- **THEN** its scripts run without a prompt

#### Scenario: Scripts changed outside Blue

- **WHEN** another program changed the project's scripts
- **THEN** Blue asks again and says that the scripts changed

#### Scenario: Copied project

- **WHEN** a user opens a copy or saves the project under another name
- **THEN** the new file has no permission

#### Scenario: Withdraw

- **WHEN** a user removes the project in the settings
- **THEN** the next action that needs a script asks again

### Requirement: Clips on the shared clipboard

A copied or cut clip SHALL paste into another Clips slot, the Score and Blue Live wherever the target can hold its content, as one undoable step.

#### Scenario: Paste a clip into the Score

- **WHEN** a user copies a clip and pastes on a Score layer
- **THEN** one pass of its content appears at the paste position and one undo removes it

#### Scenario: Audio clip and Blue Live

- **WHEN** a user copies an audio clip and opens the menu of a Blue Live cell
- **THEN** Paste is not offered

#### Scenario: Place a scene

- **WHEN** a user chooses Place in Score on a scene
- **THEN** the placement preview opens

### Requirement: Clips edits rely on Undo

Blue SHALL replace an occupied slot and delete a scene without a confirmation and restore the earlier content with one undo.

#### Scenario: Occupied slot

- **WHEN** a user drops, moves or pastes a clip onto an occupied slot
- **THEN** the slot is replaced at once and one undo restores it

#### Scenario: Delete a scene

- **WHEN** a user deletes a scene that holds clips
- **THEN** it disappears at once and one undo restores the scene and its clips

### Requirement: Remembered control ports and client configuration

The desktop SHALL remember the preferred OSC and MCP ports and let the user copy an MCP client configuration while the server runs.

#### Scenario: Reopen the application

- **WHEN** a user changes a preferred port and reopens the application
- **THEN** the port is kept

#### Scenario: Copy a configuration

- **WHEN** the server listens and the user copies a client configuration
- **THEN** it contains the port in use and the settings say that it contains a credential

### Requirement: OSC setting

The desktop SHALL offer an OSC setting that is off by default, applies to the whole application and starts OSC with the application while it is on.

#### Scenario: First start

- **WHEN** a user never changed the setting
- **THEN** no OSC socket is open

#### Scenario: Turned on

- **WHEN** a user turns the setting on and restarts the application
- **THEN** OSC listens without another action and the settings say that devices on the network can control playback

#### Scenario: Port not available at start

- **WHEN** the preferred OSC port is taken
- **THEN** the application starts normally, OSC uses the next free port and the settings show the port that senders must use

#### Scenario: No port available

- **WHEN** no OSC port can be opened
- **THEN** the application starts normally and the settings show the error

### Requirement: MCP setting

The desktop SHALL offer an MCP setting that is off by default and starts MCP with the application while it is on, on the loopback address only.

#### Scenario: First start with MCP unset

- **WHEN** a user never changed the setting
- **THEN** no MCP socket is open

#### Scenario: MCP turned on

- **WHEN** a user turns the setting on and restarts the application
- **THEN** MCP listens without another action and answers for the active project

### Requirement: Saved MCP access key

The desktop SHALL keep the MCP access key in the operating system's credential store and MUST NOT write it to the settings file, a project, a log or a plain file.

#### Scenario: Restart with a configured client

- **WHEN** a user copied a client configuration and restarts the application with MCP on
- **THEN** the client connects with the same key

#### Scenario: No credential store

- **WHEN** the system has no credential store
- **THEN** the key lasts for the session only and the settings say so

#### Scenario: Locked credential store

- **WHEN** the settings record a saved key and it cannot be read
- **THEN** MCP stays stopped, the key is not replaced and the settings offer Retry and Rotate

#### Scenario: Rotate

- **WHEN** a user rotates the key
- **THEN** requests with the old key are refused at once and after a restart

### Requirement: MCP permission prompt

Blue SHALL require a valid user grant before MCP can edit a project, control playback or render to disk. Unless the user has already allowed the operation, including in Settings, Blue SHALL ask before acting and MUST treat no answer as refusal. Grants belong to the project and server run, not a client-supplied name.

#### Scenario: First edit

- **WHEN** a client with a valid token calls an editing tool without a current grant and outside any refusal cooldown
- **THEN** Blue names the client and the project and offers Don't Allow, Allow Once and Allow Until MCP Stops

#### Scenario: Permission ends

- **WHEN** MCP stops, the project is replaced or the user withdraws the permission
- **THEN** the next call that needs it asks again

#### Scenario: Repeated requests

- **WHEN** a client keeps calling after a refusal
- **THEN** no further prompt appears for 30 seconds

### Requirement: Mixer strips follow the Orchestra

The Mixer SHALL show a strip for each instrument as soon as the instrument is added, and remove the strip with the instrument.

#### Scenario: First instrument of a new project

- **WHEN** a user adds an instrument to a new project
- **THEN** the Mixer shows a strip for it that is routed to Master

### Requirement: Empty effect window size

An effect without controls SHALL open in a small window. An effect with controls SHALL open at the size of its controls.

#### Scenario: New effect

- **WHEN** a user adds a new effect and opens it
- **THEN** its window has the small default size and can be resized

### Requirement: Track instrument menu and editor

The instrument button of a Track SHALL offer Edit Instrument, Use New Instrument, Cut, Copy and Paste. The editor SHALL provide the same editing as the Orchestra for the instrument's type.

#### Scenario: Create an instrument

- **WHEN** a user chooses an instrument type under Use New Instrument
- **THEN** the Track owns a new instrument of that type after one undoable step

#### Scenario: Edit an instrument

- **WHEN** a user chooses Edit Instrument or double-clicks the button
- **THEN** the Track's instrument opens in its own window, and an open window for that Track is brought forward instead

#### Scenario: Cut and paste

- **WHEN** a user cuts a Track instrument and pastes it on another Track or in the Orchestra
- **THEN** the target has an independent copy and the first Track has none

#### Scenario: Instrument goes away

- **WHEN** the Track or its instrument is removed or the project closes
- **THEN** the editor window closes and cannot change another instrument

### Requirement: Edits while Play is being prepared

An edit SHALL NOT cancel a Play that is being prepared.

#### Scenario: Edit before the first sound

- **WHEN** a user presses Play and edits the project before it sounds
- **THEN** playback starts, and an edit that it does not contain is heard at the next Play with a notice

#### Scenario: Edit a script before the first sound

- **WHEN** a script changes while Play is being prepared with an approved script
- **THEN** only the approved version runs for this Play, and the new version needs its own approval

#### Scenario: Withdraw a permission before the first sound

- **WHEN** a user withdraws a permission that the preparation uses
- **THEN** playback does not start and Blue says why

### Requirement: Next Play uses the saved project

Play and a clip launch from a stopped Project Audio session SHALL use the current project. A session compiled before an edit SHALL be compiled again first.

#### Scenario: Edit, stop and play with Project Audio

- **WHEN** a user edits the project during playback with Project Audio on, stops and presses Play
- **THEN** the edit is heard and Project Audio stays on

#### Scenario: Play a Score that can no longer share Project Audio

- **WHEN** an edit makes the Score unable to share a stopped Project Audio session and the user presses Play
- **THEN** the Score plays in the ordinary way and a notice says that Project Audio was turned off and why

#### Scenario: Join the Score beside sounding clips after an edit

- **WHEN** clips are playing, the project was edited and the user starts the Score
- **THEN** the clips keep playing, the Score joins as it was compiled and a notice says that the edit is heard on the next Play

### Requirement: Window frames without desktop decorations

Every Blue window SHALL show its title and working minimize, maximize and close controls when the desktop does not draw a frame.

#### Scenario: Desktop without window frames

- **WHEN** a window opens on a Linux desktop that leaves the frame to the application
- **THEN** it shows one title bar that moves, maximizes and closes the window

#### Scenario: Resize without desktop frames

- **WHEN** a user drags a side or corner of a resizable window
- **THEN** the window resizes and the content below the pointer receives no press

#### Scenario: Desktop with window frames

- **WHEN** the desktop draws the frame
- **THEN** Blue adds no second title bar

### Requirement: Floated panels without a menu bar

A floated panel SHALL NOT repeat the application menu bar and SHALL keep the project's keyboard shortcuts.

#### Scenario: Float a panel

- **WHEN** a user floats a panel on Linux or Windows
- **THEN** its window has no menu bar and the shortcuts for Save, Undo and Play still work

### Requirement: System file dialogs with types and a starting folder

Every file and folder choice SHALL use the system's dialog with the owning window as its parent. A dialog SHALL offer the file types that its command accepts and start in a useful existing folder where the system allows it.

#### Scenario: File types

- **WHEN** a user opens a dialog for one kind of file
- **THEN** the dialog offers that kind, and All Files where Electron offers it

#### Scenario: Starting folder

- **WHEN** the command has a current file, a folder used earlier in the session or a saved project
- **THEN** the dialog starts there

#### Scenario: Cancel

- **WHEN** a user cancels a dialog
- **THEN** nothing changes

#### Scenario: Dialog cannot open

- **WHEN** the system has no file dialog service that Blue can detect
- **THEN** a message says so

### Requirement: Persisted top-level window bounds and session editor bounds

The desktop SHALL persist normal bounds and display state (`normal`, `maximized`, `fullscreen`) for `main` and `settings` windows in `window-layout.json` (`version: 1`) using shared multi-display and macOS inset recovery, enforce a minimum size on main windows, and keep session-only per-target bounds for floating Effect Interface and Track Instrument windows.

#### Scenario: Reopen main and settings windows at saved bounds and display state

- **WHEN** a user moves, resizes, maximizes, or enters fullscreen in the main or Settings window, restarts Blue, and reopens the window
- **THEN** the window restores its saved bounds and display state (with windowed normal bounds preserved beneath maximized/fullscreen) and leaves the About window non-persistent

#### Scenario: Recover windows when a saved display disconnects or bounds are invalid

- **WHEN** a saved display UUID is unavailable or a window entry has off-screen, non-finite, or undersized bounds
- **THEN** the window opens clamped onto an available display or centered at its default size while preserving valid sibling entries

#### Scenario: Minimized windows do not overwrite saved normal bounds

- **WHEN** a main or Settings window is minimized
- **THEN** its previously saved normal bounds and display state remain unchanged on disk

#### Scenario: Effect interface and track instrument windows remember bounds for the session

- **WHEN** a user resizes or moves an Effect Interface or Track Instrument window, closes it, and reopens the same target in the same project session
- **THEN** it reopens at its session bounds clamped to an available display, is never written to disk, and is forgotten on project close/replace, target removal, or Reset Windows

### Requirement: Interactive and persisted internal split panes

The desktop SHALL provide interactive, accessible, keyboard-resizable split dividers and persist committed locations in `window-layout.json` (`version: 1`) for all 10 Electron `SplitId`s: `score.main`, `orchestra.outer`, `udo.workspace.outer`, `bsb.interface.properties`, `piano-roll.field-editor`, `soundfont-viewer.tables`, `pattern-object.layers`, `pattern-object.score`, `line-object.lines`, and `zak-line-object.lines`.

#### Scenario: Every registered workspace and editor split pane is interactively resizable

- **WHEN** a user opens Score, Orchestra, UDO Workspace, BSB Interface Designer, Piano Roll (with field lane), SoundFont Viewer, PatternObject, LineObject, or ZakLineObject
- **THEN** each corresponding divider can be dragged with the pointer within its minimum pane bounds matching Electron

#### Scenario: Committed split locations persist across restarts without clobbering on narrow viewports

- **WHEN** a user commits a split resize, narrows the window below the sum of preferred sizes, and restarts Blue
- **THEN** display clamps transiently while narrowed, the committed logical size remains intact on disk, and the reopened pane restores the committed size when space allows

#### Scenario: Cancelled split drags leave persisted locations and project history unchanged

- **WHEN** a user starts dragging a split divider and cancels via Escape, focus blur, window deactivation, mouse exit, app zoom, or geometry change
- **THEN** the divider returns to its baseline, no disk write is triggered, and project history stays clean

#### Scenario: Responsive splits keep horizontal and vertical sizes independent

- **WHEN** a user resizes `orchestra.outer` or `soundfont-viewer.tables` in its horizontal layout and later in its stacked/vertical layout
- **THEN** both orientations are persisted independently without overwriting each other

#### Scenario: Keyboard resize and accessibility attributes work on every split divider

- **WHEN** a user focuses any of the 10 split dividers and presses arrow keys, Shift+arrow, Home, or End
- **THEN** the divider exposes `Role::Splitter`, an accessible label, and current value, adjusts and commits its extent within bounds, and persists the committed location

#### Scenario: Reset Windows restores default window bounds and split locations across open windows

- **WHEN** a user invokes `Window → Reset Windows` while multiple windows and editors are open
- **THEN** persisted `window-layout.json` and active workbench layout clear, inactive windows do not write stale state back, all live splitters return to defaults, open main/settings/editor windows return to default bounds, and unsaved project drafts and history remain intact

### Requirement: Desktop ownership across clients and revisions

The desktop SHALL isolate incompatible preference formats, preserve shared library interoperability, check ownership before destructive changes and reconcile active playback with accepted edits.

#### Scenario: Alternate applications and edit a composition

- **WHEN** a composer alternates Electron and GPUI on one profile and edits an instrument
- **THEN** both clients retain their settings, the shared library remains accessible and unrelated mixer strips survive

#### Scenario: Edit during playback

- **WHEN** a user edits and undoes a clip while its previous revision is being published
- **THEN** a subsequent launch uses the latest accepted clip or reports a refusal without silently claiming stale audio is current

#### Scenario: Interact with a narrow Score

- **WHEN** the composer narrows the layer header, navigates horizontally during playback or resizes after naming a layer
- **THEN** tempo and layer actions remain reachable, manual navigation suspends follow for that run and the first divider press settles the pending name without resizing

#### Scenario: Save independent geometry

- **WHEN** a window reports a geometry change after another panel updates its split
- **THEN** the unrelated split does not invalidate that window's geometry and earlier events cannot undo Reset Windows

#### Scenario: Publish rendered or imported media

- **WHEN** rendering or validating dropped media finishes after a conflicting change
- **THEN** the desktop refuses an invalid render, protects competing files and prevents a superseded recording from replacing a newer drop

### Requirement: Predictable desktop editing and history

The workbench SHALL expose a single Undo and Redo pair for the focused context, preserve independent local input history and publish an explicit multi-buffer Apply as a single reversible change.

#### Scenario: Rejected compound change

- **WHEN** the last pending Track buffer fails validation
- **THEN** the prior document, revision, undo and redo entries and all drafts remain available

#### Scenario: Project and text history

- **WHEN** a user invokes the standard history shortcut with Score focus
- **THEN** exactly one project entry moves in the requested direction in the owning window
- **AND** invoking it inside a local input cannot consume an unrelated project entry

#### Scenario: Pending text and playback

- **WHEN** Play is requested with edited shared text
- **THEN** valid text is applied before playback and incomplete or invalid text remains recoverable with feedback

### Requirement: Consistent Score editing surfaces

The desktop SHALL distinguish touching Score objects from overlaps, maintain visible edited state across platforms and use consistent editor splitter affordances.

#### Scenario: Fractional spacing

- **WHEN** full-width objects touch at an authored beat
- **THEN** they can reuse a lane even at fractional spacing and minimum-width markers still avoid collisions

#### Scenario: Internal editor resize

- **WHEN** the user focuses a split between editor panes
- **THEN** the resize affordance is visible and keyboard adjustment respects the editor limits

#### Scenario: Fresh Score without a selected phrase

- **WHEN** the initial or reset layout has no GenericScore target
- **THEN** the bottom edge shows the Mixer and Output rail without an additional collapsed editor strip
- **AND** the Score Object Editor can reopen in its remembered area when requested

### Requirement: Desktop type roles

Application-owned GPUI text SHALL use Blue’s seven roles with paired size and line height, a minimum 11-unit application size at 100% zoom and explicit ownership for exceptions.

#### Scenario: Scale a role

- **WHEN** changing zoom
- **THEN** type and line height scale together and Headline retains bold emphasis at the Body metrics

#### Scenario: New raw size

- **WHEN** application code assigns an unapproved text size
- **THEN** ordinary desktop tests report the location while documented authored values remain independent

### Requirement: Shared desktop control styling

Blue SHALL give controls semantic color and type states, visible focus and accessible names. Workbench menus SHALL remain navigable at constrained sizes.

#### Scenario: Inherited component styling

- **WHEN** a shared Kit control overrides its enclosing text size
- **THEN** its Blue label or input uses the applicable role and retains its accessible name and action

#### Scenario: Constrained menu

- **WHEN** a dock popup exceeds the available height
- **THEN** the user can scroll to further commands and navigate them by keyboard without changing project state

### Requirement: Initial Score workspace and transport layout

The workbench SHALL honor stored layouts and give the Score the available space on initial and reset project layouts, independently of automatic draft selection.

#### Scenario: Open a score with an initial draft target

- **WHEN** opening with default layout or resetting windows
- **THEN** the bottom editor does not take space merely because an object is editable and minimized tools are reachable

#### Scenario: Return to a saved layout

- **WHEN** a user explicitly docked or revealed an editor
- **THEN** the stored state takes precedence and the same project and drafts remain available

#### Scenario: Constrained transport

- **WHEN** the readouts and controls cannot fit on one row
- **THEN** a wrapped layout preserves access, legibility and Score alignment

### Requirement: Panel and authored editor visual checks

The desktop SHALL preserve access to panel controls and respect authored BSB geometry independently of its chrome. Visual evidence SHALL identify the state inspected and unresolved gaps.

#### Scenario: Compare a panel

- **WHEN** a route is evaluated at both reference sizes
- **THEN** the audit distinguishes visual differences, absent content and untested interactions

#### Scenario: Nested authored controls

- **WHEN** a BSB group includes child bounds beyond its configured dimensions
- **THEN** its effective geometry accounts for the children and padding and remains consistent with hit testing after zoom

### Requirement: Repeatable visual and accessibility regression checks

Blue SHALL support opt-in, repeatable desktop captures with checked route and viewport identity. Ordinary desktop checks SHALL independently exercise accessibility and geometry.

#### Scenario: Refresh comparison images

- **WHEN** a developer captures the desktop with the documented fixture
- **THEN** each requested size contains Welcome and every expected active panel, with no changes to user documents or preferences

#### Scenario: Invalid destination

- **WHEN** a capture destination contains previous work
- **THEN** capture refuses to overwrite it

#### Scenario: Control regression

- **WHEN** a checked control loses its accessible name or leaves the tested viewport
- **THEN** an ordinary desktop test fails independently of screenshots

### Requirement: BlueX7 keyboard voice bank selection

The BlueX7 bank chooser SHALL reveal keyboard focus and import only the confirmed slot into the original target.

#### Scenario: Choose an offscreen voice

- **WHEN** keyboard navigation moves to the end of the bank and confirms
- **THEN** the last voice is visible and its import can be undone

#### Scenario: Cancel or close

- **WHEN** the user cancels selection or closes the requesting frame before a reply
- **THEN** no voice is applied

### Requirement: Focused media preview keyboard controls

Blue SHALL provide keyboard access to audio file preview without changing the independent project performance or capturing text field input.

#### Scenario: Reveal player

- **WHEN** F6 reaches the application
- **THEN** the Audio File Player is revealed without creating a second instance

#### Scenario: Seek and stop

- **WHEN** the waveform owns focus and the user seeks or presses Escape
- **THEN** only local preview is affected and position stays within the recording

### Requirement: Output log commands and focus

The Output pane SHALL support copying and clearing displayed messages without modifying project history or losing later messages.

#### Scenario: Clear while active

- **WHEN** the user clears the log and the engine appends more output
- **THEN** previously cleared text stays hidden and later messages remain visible

#### Scenario: Copy output

- **WHEN** the user invokes Copy for available log text
- **THEN** the clipboard receives the text and the project stays unchanged

#### Scenario: Select Output text

- **WHEN** a composer drags in either direction across characters or lines, or double-clicks a word in a docked, detached or preview Output surface
- **THEN** visibly select the corresponding Unicode text even after horizontal scrolling, and copy only that range through the platform shortcut or Edit menu without intercepting neighboring editors

#### Scenario: Keep the selected stream separate

- **WHEN** the composer selects status, syntax, diagnostics, a project notice, Project Messages or engine text
- **THEN** copy only from that source, preserve Select All, Copy All and Clear, and never modify project history

#### Scenario: Read during output delivery

- **WHEN** more output arrives during selection
- **THEN** preserve the reading position and remaining selection, trim evicted content and exclude fresh deliveries, and discard obsolete ranges on replacement or Clear

### Requirement: Recover from missing or externally modified save targets

Blue SHALL preserve in-memory changes and identify a recovery action when a project disappears or a competing save prevents publication.

#### Scenario: Missing file

- **WHEN** the destination no longer exists
- **THEN** Save identifies the affected path and recommends Save As without recreating it

#### Scenario: Competing publication

- **WHEN** a peer has modified the target
- **THEN** the peer’s file remains untouched and a new destination can receive the current edits

### Requirement: Close dock tabs on hover

A closable tab SHALL expose a close control on hover without moving its label or neighboring tabs. Closing SHALL respect the existing pane policy.

#### Scenario: Enter and leave a tab

- **WHEN** a pointer moves across eligible tab content
- **THEN** the close mark appears on hover and disappears on exit with stable layout

#### Scenario: Guard drafts

- **WHEN** a user requests close on a tab with protected pending work
- **THEN** the existing close decision owns the transition and cancellation keeps the work

### Requirement: Keep editing targets reachable under in-window menus

The desktop SHALL account for the in-window menu when sizing the Score and wrapped controls. Compact spacing SHALL preserve keyboard access.

#### Scenario: Constrained window

- **WHEN** the menu and compact transport share a short window
- **THEN** the visible menu remains keyboard accessible and the focused note can be selected at maximum application zoom

#### Scenario: Wrapped controls

- **WHEN** a third row contains All Notes Off and space is constrained
- **THEN** the visible actions fit in the toolbar and the Score remains reachable

### Requirement: Compact Score navigation and management

The Score SHALL remove the inline zoom stepper, combine Root with its disclosure and expose Score Manager through a labeled gear with a hover border.

#### Scenario: Manage the Score

- **WHEN** the pointer enters the gear and activates it
- **THEN** the button shows its hover affordance and opens the existing manager

#### Scenario: Navigate nested objects

- **WHEN** a user opens the path menu
- **THEN** the current path and existing ancestor actions remain accessible

### Requirement: Direct layer creation from the Score

The Score SHALL offer a double-click target beneath each editable top-level group to append a layer in that group.

#### Scenario: Append in place

- **WHEN** a composer double-clicks the spacer below one editable group
- **THEN** one new layer appears in that group and a single Undo restores the original layout

#### Scenario: Edit a chain

- **WHEN** a composer activates a note processor control
- **THEN** the editor targets the requested layer or group without adding a layer

#### Scenario: Hover a compact append spacer

- **WHEN** a composer hovers an editable header spacer
- **THEN** reveal only a centered plus on the unchanged dark background
- **AND** align both spacer columns at 20 logical units across zoom levels and scrolling
- **AND** keep the group context menu on the header side and blank Score selection on the canvas side

### Requirement: Select and push Score layers

The Score SHALL select layers from their headers and push a contiguous top-level selection up or down by one row in the same group.

#### Scenario: Move a block

- **WHEN** a focused contiguous selection has a preceding sibling and the composer presses Alt+Up
- **THEN** the selection moves one position with internal order intact and a single history entry

#### Scenario: Boundary

- **WHEN** a selection spans groups or is already at the requested edge
- **THEN** the request leaves history and authored data unchanged

### Requirement: Layer and group context actions

Score headers and spacers SHALL expose commands scoped to their current owner and confirm destructive changes before publication.

#### Scenario: Context on a selected block

- **WHEN** a contiguous block is targeted on one of its selected rows
- **THEN** Push moves the block one valid sibling position, Add requires one row and Remove previews the entire selection

#### Scenario: Nested editing

- **WHEN** a composer inserts above or below a same-name row in an open PolyObject
- **THEN** only that container changes and the root group commands cannot delete its owner

#### Scenario: Group command

- **WHEN** a group has no layers
- **THEN** its spacer still offers append and supported group management

#### Scenario: Abandoned removal

- **WHEN** confirmation is cancelled or its captured frame, revision, scope or selection changes
- **THEN** no removal runs and no subsequent row inherits the target

#### Scenario: Pattern source access

- **WHEN** a Pattern header opens its menu
- **THEN** Edit Sound Object precedes Add, no height menu appears and Properties and Edit Sound Object both reach the owning source

### Requirement: Scoped Score height controls

The workbench SHALL offer independent row, selection and group height commands and an aligned resize preview.

#### Scenario: Unselected context row

- **WHEN** a menu opens on an unselected row
- **THEN** This Layer resolves that row and Selected Layers retains the pre-existing targets

#### Scenario: Fixed row

- **WHEN** a selected range contains a Pattern layer
- **THEN** selected resize is disabled with a reason and no partial drag starts

#### Scenario: Interrupted resize

- **WHEN** a drag previews a height change then loses focus
- **THEN** the canvas and header both return to their committed heights without a command

#### Scenario: Single target inputs

- **WHEN** a selected row has handle focus among several selected rows
- **THEN** arrows change only that row by one unit or ten with Shift, Home and End reach the limits and Enter or Space opens the menu without starting transport

#### Scenario: Wheel ownership

- **WHEN** the height modifier is used over a row in a selection
- **THEN** only the hit row steps through presets, while an active handle drag suppresses wheel changes and timeline zoom

### Requirement: Select Score objects by row and beat

The blank Score and Track menus SHALL replace object selection in active container order using the context row or beat, without editing authored data.

#### Scenario: Layer selection

- **WHEN** Select Layer targets a Track containing clips and ordinary entries
- **THEN** only that row’s selectable items are returned in their stored order with correct editor targets

#### Scenario: Inclusive boundaries

- **WHEN** the chosen beat is 4 and objects span [1,4], [3,5] and [4,6]
- **THEN** Before includes only the first and After only the third across eligible rows, using end ≤ 4 and start ≥ 4 respectively

#### Scenario: Empty nested view

- **WHEN** a valid boundary command has no matches in a nested view
- **THEN** the object selection clears without selecting root objects

#### Scenario: Stale menu

- **WHEN** navigation or a rejected draft invalidates an open menu
- **THEN** the command leaves selection, history and playback unchanged

#### Scenario: Equal Track starts

- **WHEN** an authored clip, object and second clip all start at the context beat
- **THEN** Select Layer and Select All After both retain clip/object/clip order and their distinct editor targets

### Requirement: Pattern Layer Group grid gestures

Score SHALL render Pattern Layer Groups on the shared beat axis and commit at most one command per completed stroke.

#### Scenario: Skipped cells

- **WHEN** a press on inactive cell 2 moves to cell 6 over a different row and back to 4
- **THEN** cells 2 through 6 on the pressed row are active and no other row changes

#### Scenario: Erase and cancel

- **WHEN** a stroke starts on an active cell and loses focus before release
- **THEN** the erase preview disappears without changing the project

#### Scenario: Shared geometry

- **WHEN** the user scrolls and changes magnification
- **THEN** active block edges, hit tests and the single playhead agree with ruler beats

#### Scenario: Reachable last cell

- **WHEN** painting activates index 16 at length 4
- **THEN** the grid contributes 68 beats to horizontal extent, erasing back to index 15 contributes 64 and undo and reload recompute from active cells without counting padding

#### Scenario: Embedded source navigation

- **WHEN** the grid replaces the source bar
- **THEN** the header still opens the correct same-name GenericScore or supported non-Generic source without creating an occurrence selection

#### Scenario: Change the Pattern Layer Group step length

- **WHEN** the composer chooses Set Step Length… on a group spacer
- **THEN** the dialog displays the current length in beats and applying a different valid integer updates that group in one undoable operation

#### Scenario: Invalid or cancelled length

- **WHEN** the composer enters a fractional, nonpositive, malformed or overflowing length
- **THEN** the dialog explains the error and blocks submission, and Cancel or Escape discards the draft without changing cells, timing or history

### Requirement: Pattern cell clipboard and source commands

Pattern grid commands SHALL transfer active offsets independently of Score objects and open properties for the owning source.

#### Scenario: Inactive cell

- **WHEN** the menu targets an empty cell
- **THEN** Cut, Copy and Delete are disabled, Paste requires a pattern shape and Properties targets the row source

#### Scenario: Atomic cut

- **WHEN** a cut is rejected after its row has been removed
- **THEN** the previous clipboard remains usable and no other row is cleared

#### Scenario: Relative paste

- **WHEN** a shape extends beyond the last destination row
- **THEN** only valid unique offsets within that group activate in one reversible command and unrelated cells remain untouched

#### Scenario: Clipboard isolation

- **WHEN** a user copies a cell, undoes a deletion and pastes to another row
- **THEN** the active flag transfers without replacing either source or changing the independent object clipboard

#### Scenario: Same-name sources

- **WHEN** an active or empty cell on a same-name GenericScore or non-Generic row opens Properties
- **THEN** the target matches Edit Sound Object on that header or explicitly reports the unsupported editor without retargeting

### Requirement: Edit an embedded PatternObject grid

The desktop SHALL open the correct embedded PatternObject grid by row and source identity.

#### Scenario: Opening a source

- **WHEN** the second of two same-name rows opens its PatternObject editor
- **THEN** it displays the second grid without selecting an occurrence or moving any outer trigger

### Requirement: Route Track header focus independently of child controls

Focused MIDI routing SHALL distinguish Track header selection, explicit instrument focus and independent child controls.

#### Scenario: Independent focus

- **WHEN** a primary press extends the layer selection to another Track header
- **THEN** the range follows layer rules and future focused MIDI input targets that Track

#### Scenario: Child controls

- **WHEN** a different Track’s mute, solo, automation or resize control is operated
- **THEN** the control works without taking MIDI focus, while the instrument button retains its explicit focus action

#### Scenario: Held notes

- **WHEN** focus changes between note-on and note-off
- **THEN** the original voice is released and no extra project edit is recorded for focus

### Requirement: Protect detached Track edits across same-name replacement

Detached Track instrument editors SHALL reject obsolete asynchronous responses across assignment changes.

#### Scenario: Same-name replacement

- **WHEN** a Track receives another instrument of the same name and kind
- **THEN** its one surviving editor reflects the replacement and a same-name sibling stays independent

#### Scenario: Obsolete reply

- **WHEN** an old import or close reply arrives after replacement and undo
- **THEN** it cannot change the restored instrument, dismiss a newer draft or consume redo

#### Scenario: Cancelled close

- **WHEN** a musician cancels a close prompt with unapplied code
- **THEN** the original draft remains recoverable in its frame

### Requirement: Qualify BSB slider-bank hit regions and recall

The BSB editor SHALL resolve slider-bank input to the visible member across zoom, native font substitution and preset recall.

#### Scenario: Bank edges

- **WHEN** a scaled nested bank is scrolled and its last visible member is pressed
- **THEN** the painted member receives input and padding cannot trigger another control

#### Scenario: Recall after cancellation

- **WHEN** zoom cancels a drag before a different preset is recalled
- **THEN** the preview is gone and recall updates the intended members with one undoable edit

### Requirement: Display live BlueX7 automation in the open editor

An open BlueX7 editor SHALL display confirmed automated operator values from the current playback binding as read-only transient state.

#### Scenario: Live observation

- **WHEN** a confirmed pass reports a new value for the selected automated operator
- **THEN** only its matching display changes and no manual write is sent

#### Scenario: Lost ownership

- **WHEN** the pass or assignment changes before an observation returns
- **THEN** the old sample cannot appear on another voice and the saved value or an explicit unavailable state replaces live data

### Requirement: Show JMask graph crosshair and point coordinates

The JMask table graph SHALL show the active crosshair, marker and coordinates using the same constrained geometry as the gesture.

#### Scenario: Pointer feedback

- **WHEN** the pointer approaches a point on a scrolled graph
- **THEN** the marker, crosshair and coordinates refer to the same graph location without dirtying the project

#### Scenario: Constrained edit

- **WHEN** a point moves against a locked boundary and the drag is cancelled
- **THEN** the preview reports the constrained value and cancellation restores the saved curve

### Requirement: Qualify Tracker note entry across keyboard layouts

Tracker SHALL follow Electron’s note and shortcut interpretation on qualified keyboard layouts while respecting text input ownership.

#### Scenario: Logical key

- **WHEN** a supported note character is entered on either documented layout with the note grid focused
- **THEN** the pitch and cursor motion match Electron for that character

#### Scenario: Composition and commands

- **WHEN** an IME, text field or reserved shortcut owns the keystroke
- **THEN** the grid does not insert a note or change octave as a side effect

### Requirement: Apply a detached Track body to Project Audio

The focused Track body shortcut and Apply to Audio control SHALL settle pending text once through history and submit only a matching committed body. The detached editor SHALL present the visible body's relationship to the confirmed source for new notes independently of project dirtiness. A status update MUST NOT submit code or change history.

#### Scenario: Pending composition

- **WHEN** the user applies during IME composition
- **THEN** submission waits for successful settlement and a conflict leaves the draft recoverable

#### Scenario: Old editor

- **WHEN** a Track is replaced or its frame closes before completion
- **THEN** a delayed reply cannot update another editor or trigger another submission

#### Scenario: Return to the confirmed text

- **WHEN** A is confirmed, B is committed and saved without Apply and the composer types A back into the eligible Track editor
- **THEN** B shows Modified before the edit and A clears the indication without saving, committing or applying A
- **AND** undoing the draft back to B restores Modified

#### Scenario: Edit during a request

- **WHEN** B shows Applying and the composer types a different draft C
- **THEN** C shows Modified and another submission is blocked while B is pending
- **AND** success or refusal for B cannot mark C applied or failed, submit C or discard it

#### Scenario: Refusal and recovery

- **WHEN** the displayed submitted body is definitively rejected or restored to its previous version by the performer after initialization fails
- **THEN** the rejected text shows Failed with an accessible diagnostic and the previous confirmed body remains available for comparison
- **AND** correcting the text or explicitly retrying it reflects the new state without duplicating a project edit

#### Scenario: Eligibility and replay

- **WHEN** the current project pass is known to exclude Track replacement
- **THEN** the control explains Next Play and does not submit source
- **AND** stopping or replaying clears old pass indications and reopening an eligible editor uses only its own current pass

### Requirement: Refresh literal Machine clips on repeat

The launcher SHALL retain the active instance and switch confirmed edits at the next eligible wrap.

#### Scenario: Edit while playing

- **WHEN** a loop and a one-shot have started when text changes
- **THEN** the loop adopts the confirmed revision at wrap and the one-shot finishes its original notes

#### Scenario: Failed refresh

- **WHEN** an edit cannot produce a valid revision
- **THEN** the last valid loop continues with a named notice until corrected or stopped

### Requirement: Audio bin launch from Clips

Player SHALL route an eligible one-shot or looping bin through the existing launcher and preserve the current transport on failed admission.

#### Scenario: Denied media

- **WHEN** the user launches without a grant or the engine lacks the reader capability
- **THEN** a diagnostic identifies the failure and no second player starts

#### Scenario: Stop and replay a looping audio bin

- **WHEN** the selected recording changes on disk after the loop starts
- **THEN** repeats retain the captured bytes until stopped and a fresh authorized run uses the current recording

#### Scenario: Edit after queuing

- **WHEN** the user edits a looping audio bin after an initial or subsequent launch has been queued
- **THEN** the admitted launch and repeats retain their submitted snapshot subject to grant and cancellation checks, further launches on that session are refused, and Track Stop remains available
- **AND** Track Stop keeps the session while global Stop retires it so fresh playback uses the edit

#### Scenario: A delayed action after relaunch

- **WHEN** a delayed bin, Track Stop, scene or Return action arrives after an affected Track has restarted the same instance
- **THEN** Clips rejects the stale action even after later polls omit the launch receipt
- **AND** ordinary clock ticks and unrelated Track launches preserve the action, while a partially cancelled scene requires a fresh cancellation for its remaining members
- **AND** the worker checks its own latest observation before an action can cancel or mark deferred launches and again before releasing a deferred launch, including when the panel has yet to poll

### Requirement: Keyboard movement of source edges

Focused source boundaries SHALL support Left and Right at 10 ms, Shift at 1 ms and Alt or Option at one source frame. Each accepted physical press SHALL produce one reversible range edit.

#### Scenario: Exact frame

- **WHEN** the user presses Option+Right on a focused end at 48 kHz
- **THEN** the end advances one source frame regardless of output rate or zoom and survives reopen

#### Scenario: Competing input

- **WHEN** the event repeats, a text input owns focus, or the selected clip has changed
- **THEN** no stale range or duplicate history entry is published

#### Scenario: At a limit

- **WHEN** the edge cannot advance without crossing the other edge or source extent
- **THEN** the edge remains within its legal range and a no-op preserves redo

### Requirement: Floating command ownership

Blue SHALL check command and prompt ownership across detached frames.

#### Scenario: Cancelled prompt

- **WHEN** a detached editor cancels a native prompt
- **THEN** the originating draft survives and the other project is unchanged

#### Scenario: Restoration

- **WHEN** a floating group is restored
- **THEN** the report checks tab order, presentation and single ownership

### Requirement: Control dispatch integrity

The desktop SHALL treat failed access to shared permission or dispatch state as loss of authority. It MUST NOT interpret uncertainty as authorization or proof of non-delivery.

#### Scenario: Failed reply coordination

- **WHEN** a pending reply can no longer establish permission after a worker failure
- **THEN** retire it once without launching new work, publishing a file or applying an edit.

#### Scenario: Uncertain launch

- **WHEN** a command may have reached the engine
- **THEN** do not repeat the request or start a fallback without a correlated, definitive outcome, and ignore stale acknowledgements from other runs.

### Requirement: Clip refresh failure recovery

The desktop SHALL retire a Clip pass whose refresh worker or coordination state has failed. It MUST NOT use untrusted fingerprints or publish stale queued work.

#### Scenario: Refresh preparation fails

- **WHEN** the worker unwinds or synchronization fails
- **THEN** wake both participants, reject queued and retried updates and end the affected pass with a failure distinct from ordinary Stop.

#### Scenario: Acknowledgement during Undo

- **WHEN** the engine accepts an update while a newer revision is requested
- **THEN** record the accepted baseline before exposing the change, or retire the pass on failure. A new Play uses an independent channel.

### Requirement: Retirement of untrusted live playback state

The desktop SHALL retire a live run with untrusted playback state and prevent its controls, observations and pending work from affecting subsequent playback.

#### Scenario: Failure during preview or dispatch

- **WHEN** the active run cannot trust its desired state, routing projection or observation
- **THEN** fail the pass, retire pending previews and outstanding writes, and leave the committed project intact.

#### Scenario: Restart after failure

- **WHEN** the user starts a new performance and a stale completion arrives
- **THEN** ignore the old completion and use only the new pass for playback and metering.

### Requirement: Independent project recovery and missing example choices

The desktop SHALL preserve committed unsaved edits independently of explicit Save and SHALL offer recovery without overwriting source material or inheriting trust. It SHALL require a fresh choice before repairing conflicting records for a missing Examples folder.

#### Scenario: Recover after forced exit

- **WHEN** a published dirty copy outlives its window
- **THEN** the next launch offers a separate unsaved document without prior grants

#### Scenario: Keep ownership

- **WHEN** two windows edit a file or another writer owns its sibling
- **THEN** each private record remains independent and cleanup preserves foreign bytes

#### Scenario: Undo and replacement

- **WHEN** a save, accepted discard, revert or undo to clean overtakes queued work
- **THEN** stale writes cannot recreate retired work and a veto cannot retire a valid copy

#### Scenario: Repair Examples safely

- **WHEN** a user chooses how to handle missing Examples
- **THEN** only a confirmed current choice may populate an absent folder without changing legacy data

### Requirement: Review abandoned temporary Csound documents

The desktop SHALL offer review of abandoned CSD snapshots with Keep as default, never remove project recovery data, and refuse deletion of active, replaced or unverifiable Rust-owned snapshots.

#### Scenario: Legacy project folder

- **WHEN** an old generated candidate exists beside a project and another window opens that folder
- **THEN** a single review lists candidates and cancellation leaves every file intact

#### Scenario: Abnormal termination

- **WHEN** a new launch encounters a Rust-owned snapshot from an exited session
- **THEN** only matching inactive snapshot bytes are eligible for cleanup

#### Scenario: Replaced or failed entry

- **WHEN** a file is changed or cannot be removed after a prompt
- **THEN** the remaining results are reported individually and unrelated files survive

### Requirement: Bound redraw work for transport and generated code

The desktop SHALL isolate stationary transport updates from unnecessary Score work and SHALL keep project edits independent of the modal CSD editor. Visible results SHALL correspond to the current project and playback position.

#### Scenario: Progress without scrolling

- **WHEN** the player advances with a stationary viewport
- **THEN** the position advances without rebuilding the score projection or recreating visible rows

#### Scenario: Reveal

- **WHEN** a user requests realtime CSD after several committed edits
- **THEN** the dialog shows the current result without replaying earlier updates

#### Scenario: Gestures

- **WHEN** scroll, zoom or a document change invalidates a drag
- **THEN** a stale release cannot change committed state

### Requirement: Local Track publication and project command ownership

The desktop SHALL keep unrelated drafts intact when a Track editor closes. It SHALL provide actionable feedback or carry out a requested Score action after settling valid text and SHALL retire work at most once across competing shutdown paths.

#### Scenario: Two drafts

- **WHEN** a user applies one closing Track window while another draft is unfinished
- **THEN** one project history entry includes only the closing Track and the other text remains editable

#### Scenario: Superseded prompt

- **WHEN** the owner, revision or editor changes
- **THEN** a late reply cannot publish or discard a replacement

#### Scenario: Competing close

- **WHEN** workbench, root and window retirement overlap
- **THEN** live services and child windows are released safely even if only weak owners remain

### Requirement: Reliable pass errors and preference failure reporting

The desktop SHALL match structured pass failures to their run and count and SHALL inform users of preference publication failures without committing unverified settings.

#### Scenario: Independent wording

- **WHEN** the engine changes its message while the typed failure still matches
- **THEN** the client classifies the completed pass correctly and preserves unrelated errors

#### Scenario: Prior peer

- **WHEN** a peer lacks typed details
- **THEN** legacy terminal errors continue to work

#### Scenario: Preference write blocked

- **WHEN** a write fails and a later attempt succeeds
- **THEN** failure is observable, bounded and can be resolved without losing other writers’ settings

### Requirement: Output reading position and Score control verification

Output SHALL follow appends at the end and preserve the reader’s position elsewhere. Score controls SHALL expose visible keyboard focus and activation without disrupting text input.

#### Scenario: Read earlier messages

- **WHEN** a new line arrives while the reader is away from the bottom
- **THEN** the visible context is preserved where retained in the buffer

#### Scenario: At the end

- **WHEN** the user returns to the end or clears the view
- **THEN** subsequent messages are visible without exposing cleared output

#### Scenario: Keyboard controls

- **WHEN** focus traverses enabled Score actions
- **THEN** the focused command is identifiable and can be invoked from the keyboard

### Requirement: Open project recovery copies

The desktop SHALL accept .blue~ through ordinary project Open and drops. It MUST validate and confirm recovery, preserve the source, and open only a separate unsaved document without media or execution grants.

#### Scenario: Explicit selection

- **WHEN** the composer chooses a valid inactive .blue~ in File, Welcome or a drop
- **THEN** identify it as a recovery copy even if the original is newer and offer Cancel and Recover

#### Scenario: Missing original

- **WHEN** the original is missing for a direct selection or Recent Projects entry and a valid copy survives
- **THEN** explain the missing original and required .blue save before offering recovery

#### Scenario: Unavailable or changed file

- **WHEN** the original is inaccessible, the copy is invalid or active, or a path or initiating view changes while asking
- **THEN** refuse the unsafe recovery without treating access errors as absence or changing either file

#### Scenario: Save recovered work

- **WHEN** recovery succeeds and the user saves
- **THEN** suggest the original name and folder in Save As, accept only .blue destinations, refuse replacement, preserve the backup through cancellation, failure and success, and exclude it from Recent Projects

### Requirement: Coordinated project close and quit

Blue SHALL resolve dirty project close using Save, Don't Save or Cancel. It MUST reuse draft validation and save checks and MUST address each owning project at most once per Quit pass.

#### Scenario: Saving before close

- **WHEN** Save is selected for a dirty project
- **THEN** the project closes only after successful publication, using Save As when untitled or recovered
- **AND** cancellation, invalid edits, competing writes and stale answers leave unresolved work available

#### Scenario: Sequential quit

- **WHEN** Quit reaches multiple projects including detached editors
- **THEN** Blue focuses each owner in turn and waits for its decision and any save before continuing
- **AND** cancellation or rejection stops the pass without closing the unresolved owners

#### Scenario: Last project

- **WHEN** File → Close Project succeeds on the last project
- **THEN** Blue stays open on Welcome
- **AND** Close Window and Quit retain normal last-window shutdown

### Requirement: Explicit audio folder choice for desktop projects

The workbench SHALL offer optional local audio folder access when a saved editable project opens with repairable audio references and no grant. It SHALL wait for recovery and temporary CSD review, validate the selected folder, and keep authorization confined to the current project session and separate from script permissions.

#### Scenario: Open a project with moved recordings

- **WHEN** a composer opens a project through File without launch grants and chooses a valid audio folder
- **THEN** Blue checks references under that folder and offers the existing undoable repair for unresolved paths only

#### Scenario: Skip or retry audio access

- **WHEN** the composer declines access, cancels the folder choice or selects an inaccessible folder
- **THEN** Blue leaves the project editable without a grant, reports a failed selection and allows retry from Missing Audio Assets

#### Scenario: Unsaved recovery and stale choices

- **WHEN** an unsaved recovery copy opens or a pending choice belongs to a closed, replaced, retargeted or changed project
- **THEN** Blue neither infers nor installs audio access and opens no stale repair dialog

### Requirement: Optional Jython user library

Program Settings SHALL accept a full user Python library folder or an empty value. Desktop projects SHALL capture the applied choice on activation and pass it only to authorized Java sessions, preserving the helper's packaged module precedence.

#### Scenario: Apply and activate

- **WHEN** a user applies a folder and opens, reverts or recovers a project
- **THEN** no script starts or gains permission from the preference and an already active unrelated project retains its previous choice

#### Scenario: Import in a trusted project

- **WHEN** an authorized Jython session imports a personal module or a module also present under packaged pythonLib/blue
- **THEN** the personal module is available and the packaged module wins a name conflict

#### Scenario: Cancel or fail

- **WHEN** a user cancels the preference draft, cancels execution before initialization or supplies a missing folder
- **THEN** cancellation preserves the saved preference or prevents launch respectively, and the missing folder produces an actionable diagnostic without creating it

### Requirement: Multiple project navigation

Blue SHALL accept multiple project selections from Welcome and File Open, resolve aliases by file identity, and expose Previous Project and Next Project for live project owners.

#### Scenario: Another copy

- **WHEN** the composer selects a file already open for editing
- **THEN** inform the user when it is already open in the current project, or offer a switch to the existing owner without creating another editor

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

### Requirement: Command-line project opening and compilation

The desktop SHALL resolve native caller-relative paths and absolute local file URIs, process positional inputs independently and keep launch permissions limited to one named project. It SHALL generate a whole-score disk CSD without starting the workbench when given a compile request, and SHALL never replace an existing output.

#### Scenario: Mixed positional inputs

- **WHEN** a caller names several local projects or CSDs and one cannot be opened
- **THEN** Blue identifies the failed input and opens the other files independently, with positional projects read-only and no automatic script execution

#### Scenario: Ambiguous authority

- **WHEN** a caller combines a script or media permission with multiple inputs or a recovery copy
- **THEN** Blue refuses the request before opening or compiling any file

#### Scenario: Generate a disk CSD

- **WHEN** the caller supplies --compile or -c with one .blue project and optionally --output or -o with an unused .csd destination
- **THEN** Blue writes the full disk CSD to that destination or the project's sibling .csd by default, using only explicit grants

#### Scenario: Output or generation failure

- **WHEN** the destination already exists, another process creates it before publication, or loading, generation or writing fails
- **THEN** Blue returns an error without overwriting a file or publishing incomplete CSD text

#### Scenario: A recovery copy or media directory changes identity

- **WHEN** a .blue alias resolves to a .blue~ copy or an audio grant path becomes a symlink to another directory
- **THEN** Blue rejects the disguised recovery project before applying grants and never rebinds media access to the new target

#### Scenario: Startup recovery and explicit backups

- **WHEN** the caller selects several backups
- **THEN** the Welcome owner completes startup recovery and cleanup before the explicit backup questions, continues after cancellation or invalid input, and ignores stale replies

### Requirement: Stable desktop package startup probe

The desktop SHALL support a dedicated noninteractive package probe that requires no display, profile, network or audio service.

#### Scenario: Staged or packaged startup

- **WHEN** the executable receives --blue-package-probe as its only argument
- **THEN** it writes exactly blue-package-probe-v1 followed by one newline to standard output and exits successfully before initializing application services or writing profile files

### Requirement: Document-scoped project load messages

The desktop SHALL show a single transient warning toast with the compatibility warning count on a successful load and offer View Messages to reveal a separately copyable Project Messages view in Output. It SHALL preserve these warnings for the loaded document independently of engine text, notices and generation diagnostics.

#### Scenario: Migrated or recovered project

- **WHEN** a project or accepted recovery copy loads with compatibility warnings
- **THEN** the owning window displays the count without taking focus, resizing the workspace or opening Output automatically
- **AND** View Messages reveals the warnings with their diagnostic details

#### Scenario: Toast expires

- **WHEN** the warning notification expires or is dismissed
- **THEN** the Score stays in place and the warnings and their count remain available in Output
- **AND** ordinary edits, zoom and layout changes do not repeat the notification

#### Scenario: Independent logs

- **WHEN** the user clears the engine log or new output and generation errors arrive
- **THEN** Project Messages remains available and copying it includes only the load warnings
- **AND** copying the engine log excludes those warnings

#### Scenario: Replacement and failure

- **WHEN** a clean project loads, a revert succeeds or another project opens in a separate window
- **THEN** each document shows only its own warnings and stale actions cannot reveal previous results
- **AND** a failed or cancelled replacement keeps the existing document's messages intact without treating errors as successful load warnings

### Requirement: Resolve library drafts before retiring a project owner

The desktop SHALL count active and parked dirty library editors once per owner and offer Save All, Discard or Cancel separately from project file decisions before closing a project or window, quitting or replacing the project through Revert.

#### Scenario: Save editors

- **WHEN** Save All succeeds for the current editors
- **THEN** user resources are saved in library storage and shared definitions through project history
- **AND** Blue continues the original operation with any project decision still required

#### Scenario: Discard or cancel

- **WHEN** Discard is confirmed for the current editors
- **THEN** Blue abandons those drafts without writing them and continues the original operation
- **AND** Cancel instead preserves all drafts and stops the operation

#### Scenario: Unresolved work

- **WHEN** a reply is stale, a write is pending or uncertain, or a save fails or conflicts
- **THEN** Blue stops the transition, preserves unresolved edits and does not automatically retry any write

### Requirement: Desktop startup and terminal service lifetime

Blue SHALL observe every initial window result and avoid running saved remote listeners before the first usable window. It SHALL unwind an unusable startup through bounded service cleanup. Unix signal termination SHALL preserve published recovery data and request render cancellation without treating termination as consent to save or discard.

#### Scenario: All launch windows fail

- **WHEN** no requested document or Welcome window opens and there is no surviving window
- **THEN** Blue reports startup failure, retires started services and exits unsuccessfully

#### Scenario: A window survives

- **WHEN** another startup window fails before or after a successful open
- **THEN** the healthy window remains usable and saved controls start at most once

#### Scenario: Terminate a session

- **WHEN** SIGINT or SIGTERM reaches the macOS or Linux desktop
- **THEN** Blue requests terminal cleanup once, fences late listener startup and bounds the wait even if a worker stalls
- **AND** normal Quit remains subject to its existing save and cancellation decisions

### Requirement: Recover a private playback endpoint before admission

The desktop SHALL scope recovery to the first manual Project Play launch before any engine request. An endpoint startup timeout permits one automatic retry after confirmed retirement. The owner MUST show recovery status, offer Restart Audio Engine, Show Diagnostics and Cancel for an unresolved startup failure, and guard the response by current run and project state. The report MUST be copyable without exposing authored code, paths or raw engine output.

#### Scenario: Slow private listener

- **WHEN** the first private endpoint times out before admission and the owned child is reaped
- **THEN** a current Play may continue with a single fresh automatic attempt on the same prepared program and a failed attempt offers an explicit restart without a loop

#### Scenario: Lost authority

- **WHEN** the user cancels, stops, edits the project, replaces the run or closes the window before granting a restart
- **THEN** the old decision cannot start another performer

#### Scenario: Admission has begun

- **WHEN** the engine rejects Csound code or an engine mutation has an unknown outcome
- **THEN** startup recovery cannot replay that operation, project compilation, a script or a render

#### Scenario: Competing project questions

- **WHEN** another project question is active or recovery diagnostics are open
- **THEN** the owner and its detached frames serialize questions through the same lease until dismissal or loss of ownership

#### Scenario: Recovery with Output hidden

- **WHEN** manual Play recovers successfully with another editor focused
- **THEN** the transport reports recovery and confirmation without taking focus, changing panel selection or displacing project messages

#### Scenario: Unattended launch

- **WHEN** OSC or a tool requests playback
- **THEN** it cannot acquire a restart prompt or automatic recovery through the manual Play path

### Requirement: Score canvas interruption and Follow shortcut ownership

The desktop SHALL stop only the owning project's confirmed standalone selection audition on Score canvas mouse down before processing that same gesture. It SHALL apply the Follow shortcut once per eligible press to the owning project.

#### Scenario: Continue editing during a standalone audition

- **WHEN** the user presses an object or empty Score canvas during confirmed standalone audition playback
- **THEN** stop that audition before the same press selects, starts a move or resize, or starts a marquee

#### Scenario: Ignore excluded surfaces and stale stops

- **WHEN** the press targets a popup, layer resize handle or ruler, or the captured run has changed
- **THEN** leave playback intact
- **AND** never interrupt preparation, shared-session auditions, ordinary playback or another project

#### Scenario: Follow from a project or its detached Score

- **WHEN** the user presses Cmd+Shift+F on macOS or Ctrl+Shift+F elsewhere outside text input
- **THEN** toggle Follow once and reflect it in the owning project's menu and toolbar without changing history or follow-on-start
- **AND** bare F, held repeats and text editing do not toggle Follow

### Requirement: Project document identity in the main window

The owning window SHALL show `Blue - <filename>` for a saved project and `Blue - <filename> - [modified]` for one with unsaved changes on every desktop. The filename SHALL include the extension. A project without a file SHALL show `Blue - New Project - [UNSAVED PROJECT]` until its first save. Read-only previews SHALL retain their read-only indication. Active editable project drafts and unsaved history SHALL drive the native document-edited flag independently of whether a path exists.

#### Scenario: Cancel close after editing

- **WHEN** the composer edits a saved project and cancels closing it
- **THEN** the modified title and native edited indication remain in place

#### Scenario: Returning to the saved version

- **WHEN** all pending project inputs are settled and a save or history traversal returns a document to its clean state
- **THEN** the edited indication clears, the title follows the current filename including a new Save As destination and updating the indicator adds no history action

### Requirement: Configure project rulers and playhead formats

The desktop SHALL offer a combined selector for all ten SMPTE choices on existing projects, including independent Primary and Secondary playhead menus with Sync to Ruler.

#### Scenario: Choose an explicit playhead format

- **WHEN** the composer selects 59.94 fps drop-frame for Secondary
- **THEN** Secondary displays SMPTE and only an explicit SMPTE mode checks the project pair
- **AND** undo restores the project format while keeping the local readout mode

#### Scenario: Cancel a ruler draft

- **WHEN** the composer changes the primary format and dismisses Ruler Configuration
- **THEN** no edit enters history and both rulers retain their original settings

### Requirement: Composited desktop contrast

The desktop SHALL guard application text and essential controls against contrast regressions in the applied theme and custom views. Ordinary desktop checks SHALL compare normal text against 4.5:1 and essential indicators against 3:1 without rounding up.

#### Scenario: Interact with a desktop control

- **WHEN** a reviewed control rests, receives focus, is hovered, pressed or selected
- **THEN** its applicable label, edge and focus colors are checked against the surfaces they touch
- **AND** a failure identifies the affected role and measured contrast

#### Scenario: Read layered colors

- **WHEN** a reviewed foreground or background has partial opacity
- **THEN** its contrast is measured after compositing the layers in paint order
- **AND** the check leaves project-authored colors unchanged

### Requirement: One project Open command

Blue SHALL offer a single ordinary project Open action and ask before switching or replacing an existing project. Recents and project drops SHALL use the same identity and destination policy.

#### Scenario: One way to open a project

- **WHEN** the user chooses File → Open… or Cmd/Ctrl+O from a main or detached frame
- **THEN** offer the same project picker, with a separate Open Example Project command and no independent copy action

#### Scenario: Already open in this project

- **WHEN** a selected file is owned by the initiating project
- **THEN** say that it is already open here and keep its current document, edits, focus and playback

#### Scenario: Already open elsewhere

- **WHEN** a different project window owns that file
- **THEN** identify the project as already open and offer Switch to Project and Cancel, activating its unchanged owner only after explicit confirmation

#### Scenario: Choose the destination

- **WHEN** a new valid project is selected
- **THEN** open it directly from Welcome or offer Replace Current Project, Open in New Window and Cancel from a project window

#### Scenario: A safe replacement

- **WHEN** the user chooses Replace Current Project
- **THEN** resolve unsaved project and library work using normal close safeguards and replace the current project in the same window only on success

#### Scenario: Stale or unsuccessful open

- **WHEN** the user cancels, a save fails, a conflict arises or a prompt goes stale
- **THEN** leave the current document and unresolved edits intact without redirecting the request or granting access

#### Scenario: Multiple files and recovery

- **WHEN** the user opens several files or a recovery copy
- **THEN** preserve per-file checks, coalesce aliases within the batch, offer replacement at most once and keep recovery safeguards and startup questions in order

#### Scenario: The initiating owner remains the destination

- **WHEN** an earlier choice in a batch switches to another open project
- **THEN** the replacement choice for a new file still belongs to the initiating project and must identify that project
- **AND** cancellation of a switch skips that entry while cancelling the destination or replacement flow ends the remaining batch without undoing completed opens

#### Scenario: Read-only and standalone windows

- **WHEN** the selected project is already open in a read-only preview
- **THEN** identify that mode in the already-open decision without granting write or execution permission
- **AND** a standalone CSD window can open an unowned project separately without replacing the CSD

### Requirement: Reliable in-window prompt choices

Blue SHALL let users activate each displayed in-window prompt choice independently by pointer and keyboard. Each activation MUST deliver its original choice exactly once. Prompt input MUST remain isolated from the underlying window.

#### Scenario: Cancel a dirty project decision

- **WHEN** the user clicks Cancel or presses Escape during a save-before-close, quit or replacement prompt
- **THEN** the prompt dismisses, the pending transition stops and the dirty project and drafts remain available
- **AND** no save, picker or discard occurs and the user can request the transition again

#### Scenario: Proceed without saving

- **WHEN** the user activates Don't Save on a current dirty project prompt
- **THEN** Blue continues only the requested transition for that owner, subject to remaining checks
- **AND** it neither opens a save picker nor writes the project, and other owners retain their own decisions

#### Scenario: Save deliberately

- **WHEN** the user selects Save
- **THEN** Blue continues only after successful publication, using Save As for untitled or recovered work
- **AND** a cancelled picker, invalid draft, conflict or failed write leaves unresolved edits available

#### Scenario: Modal pointer and keyboard input

- **WHEN** an in-window prompt covers active controls, including at increased zoom or with long detail text
- **THEN** its choices remain reachable throughout their visible button areas and Tab and Shift+Tab move visible focus within the prompt
- **AND** Enter or Space activates the focused choice, Escape uses the explicit Cancel choice when present, and background clicks, aborted presses and key repeats cannot trigger another action

#### Scenario: An answer loses authority

- **WHEN** the prompt is abandoned or a reply belongs to a retired owner, superseded request, changed revision or changed draft
- **THEN** it cannot save, discard, close or replace a project or dismiss a newer prompt
- **AND** any surviving owner remains usable without a stuck prompt or quit pass

### Requirement: Temporary preview of a collapsed auxiliary tab

The workbench SHALL preview only the activated tab of a collapsed left, bottom or right dock over the existing workspace. Tab activation alone SHALL leave the group collapsed. Explicit Window commands, panel shortcuts, programmatic reveals and group zoom SHALL retain their established behavior. The preview SHALL dismiss on departure from its focus scope, subject to draft validation. The preview SHALL resize independently and remember its size per panel and edge.

#### Scenario: Select a collapsed tab

- **WHEN** a composer clicks a visible collapsed tab or activates it with Enter or Space after minimizing a group, collapsing a dock or restoring a closed layout
- **THEN** the selected pane alone appears and receives focus, its tab indicates expansion and the underlying workspace retains its bounds
- **AND** the same behavior applies to a lone title and to an already selected member of a multi-tab group

#### Scenario: Switch and toggle

- **WHEN** another collapsed tab is activated while a preview is visible and validation succeeds
- **THEN** the new preview replaces the previous one without docking either panel
- **AND** activating that same tab again dismisses it once and leaves its collapsed tab reachable

#### Scenario: Leave the preview

- **WHEN** a composer presses outside, moves keyboard focus to another workbench control or activates an unrelated window, including a detached panel or another project
- **THEN** after successful validation the preview hides without stealing the destination’s focus, swallowing its action or reopening on return
- **AND** the collapsed tabs remain available in their original order

#### Scenario: Interact inside a preview

- **WHEN** focus moves between the panel and its header, into a nested menu, picker or dialog it owns, or temporarily to its native prompt
- **THEN** the preview stays open through that interaction and remains open if focus returns inside it
- **AND** a subsequent departure dismisses it normally

#### Scenario: Invalid pending input

- **WHEN** a switch or dismissal would abandon a draft that fails the existing editor validation
- **THEN** the preview and pending input remain recoverable without a partial transition, and correcting or cancelling the edit permits a later dismissal

#### Scenario: Explicit panel and group actions

- **WHEN** the user pins, floats or closes the previewed panel
- **THEN** only that panel changes presentation and later focus loss does not hide a pinned or floating panel
- **AND** explicit group restore or reopening the dock restores the remaining layout, respecting tab order, selection and available size

#### Scenario: Stale focus changes and layout recovery

- **WHEN** a delayed focus check arrives after switching, reopening the same panel, resetting the layout or replacing its owning window
- **THEN** it cannot affect the current presentation or another project
- **AND** previewing alone neither creates history nor changes dirty state, and reopening a saved collapsed layout restores no transient preview

#### Scenario: Minimized tools beside a collapsed split

- **WHEN** a user minimizes an individual tool, collapses another group on that edge, previews a tab and reopens the dock with Toggle Dock
- **THEN** only the previously docked subset returns and Toggle Dock remains available before and after restart
- **AND** the individually parked tool stays minimized with its original target and position

#### Scenario: Deliberate reveal, restore or zoom

- **WHEN** the user invokes a Window command, shortcut or programmatic reveal for a collapsed panel
- **THEN** reveal its owning panel through the existing registry, without creating a duplicate
- **AND** Shift+Escape on a focused preview pins it before applying group zoom
- **AND** an explicit restore selects the visible preview in its group, or the original active tab if the preview has already been dismissed

#### Scenario: Resize over a populated dock

- **WHEN** a composer drags the inner edge of a minimized preview, even where it coincides with the splitter of an open dock
- **THEN** the preview alone changes size live, stays anchored to its rail and tracks movement beyond its original bounds
- **AND** the underlying dock retains its bounds, visibility, active tab, order and saved size through release, dismissal and reopening

#### Scenario: Remember sizes independently

- **WHEN** a composer resizes Mixer and Output to different heights, pins both, resizes the bottom dock and minimizes them again
- **THEN** each uses the common group size while docked and recovers its own preview height when reopened
- **AND** the workbench remembers separate left and right widths for each panel across layout saves and restarts, clamps to available space and accepts old layouts without preview sizes

#### Scenario: Interrupt a resize

- **WHEN** Escape, focus loss, a geometry or zoom change, preview switch, pin, float, close or layout reset interrupts a drag
- **THEN** the workbench releases capture and discards the transient size, and a stale release cannot modify the current layout
- **AND** resizing preserves draft validation, project history and dirty state

### Requirement: Resolved desktop text and workspace labels

The desktop SHALL apply the seven Blue roles to the rendered text, including nested children. At Actual Size the application floor SHALL remain 11 logical units and the layout rem 16. App zoom SHALL scale type and leading together once. Authored BSB text and geometry SHALL remain independent.

#### Scenario: Resolve inherited text

- **WHEN** ordinary rendered tests visit window roots, empty, error and recovery content, dialog and popup samples
- **THEN** unclassified content uses Body 13/16 and tests check the inner size, line height, weight, family and inherited color even under a conflicting parent

#### Scenario: Compare timing rows

- **WHEN** normal or compact Score headers show Use Tempo or BPM, Time Signature or Meter and Markers
- **THEN** each label uses muted Callout 12/15 and the checkbox keeps its accessible name and operates only while enabled

#### Scenario: Navigate workspace commands

- **WHEN** a user opens an in-window menu or selects dock, Source or CSD tabs
- **THEN** Blue-rendered menu titles and ordinary commands use Body 13/16, shortcuts use Callout 12/15, dock tabs and minimized rails use Callout 12/15 Semibold and focus, activation and close behavior remain intact

#### Scenario: Retain native menu semantics

- **WHEN** the toolkit only exposes a check state or submenu through its built-in label
- **THEN** Blue preserves the named checked and unchecked state and submenu navigation, and tracks the remaining size difference in the desktop evidence

### Requirement: Shared editor control and popup labels

Blue SHALL render standard button, checkbox, radio, select, dropdown and popup command labels including submenu contents at Body 13/16, with Callout 12/15 shortcuts. When Kit alone supplies the check state, submenu title, danger highlight or key badge, Blue SHALL retain that semantic control and record the styling constraint. Controls SHALL preserve accessible names, semantic states and action ownership.

#### Scenario: Inspect nested controls

- **WHEN** a user navigates controls, including disabled choices, and opens a dropdown
- **THEN** the inner label, selected value and choices follow their roles, focus stays visible and disabled actions cannot run

#### Scenario: Traverse a popup

- **WHEN** a user scrolls to checked, destructive and nested commands with the keyboard or pointer
- **THEN** state indicators, danger styling, names and shortcuts remain visible and dismissal or activation returns control to the correct owner without duplicate dispatch

### Requirement: Reproducible rendered typography coverage

Blue SHALL retain the direct source audit and provide reproducible checks of resolved application text across all registered panels, windows, menus, dialogs, transient states and detached frames. Evidence SHALL distinguish observed, excepted and unverified cases.

#### Scenario: Detect an inherited regression

- **WHEN** a nested child silently overrides an approved role or a required sample is absent
- **THEN** the check identifies the surface and state and reports the conflicting measurement or missing visit

#### Scenario: Compare display conditions

- **WHEN** the audit exercises 50%, 100%, 200% and 300% app zoom at normal and constrained sizes
- **THEN** results distinguish app zoom from display density and record clipping, fallback, contrast, focus and input alignment with outstanding platform checks identified

### Requirement: Perform the UI-authored composition

Blue SHALL verify playback and offline rendering in the same desktop session that created, saved and reopened the cumulative composition through its controls. The check SHALL retain the authored tempo change and distinguish simulated input, injected test conditions, measured audio and physical observations.

#### Scenario: Stop and replay the reopened project

- **WHEN** the composer starts playback, stops after progress and starts again
- **THEN** the stopped run retires before replay and replay finishes with measured stereo signal

#### Scenario: Render the authored events

- **WHEN** the composer renders the reopened composition to a new WAV
- **THEN** the file has the expected channels, sample rate, duration, pitches and silent intervals across the tempo change

#### Scenario: Cancel before publication and retry

- **WHEN** a competing file appears during another render and the composer cancels before publication
- **THEN** the worker retires, removes its staging files and preserves the competing file and prior WAV
- **AND** retrying to a fresh path produces the expected sound with the same clean project and unchanged saved bytes

### Requirement: Display the active Score snap grid

The desktop SHALL draw the enabled project snap grid behind SoundObject layer placements and the tempo curve using the same beat coordinates and scale as the respective gestures. It SHALL limit guide work to the visible range, thin dense lines without changing snap destinations and preserve input ownership.

#### Scenario: Change subdivision and disable snap

- **WHEN** the composer switches from beat to sixteenth snap at a scale showing every subdivision
- **THEN** both surfaces show quarter-beat guides at matching horizontal positions
- **AND** disabling snap hides those guides without removing ruler labels or changing authored objects or points

#### Scenario: Cross a meter change

- **WHEN** a project starts in 3/4 and switches to 7/8 at measure two
- **THEN** BAR guides include beats 0, 3 and 6.5 at sufficient scale and finer AUTO subdivisions restart at each measure
- **AND** a fixed beat grid stays anchored to zero through the change

#### Scenario: Scroll across dense steps and changing tempo

- **WHEN** the composer scrolls a sample grid or a fractional frame grid through a tempo ramp
- **THEN** overlapping visible guides remain at the same project coordinates and frame positions follow the project clock
- **AND** dense views can omit intermediate lines while gestures retain every valid destination

#### Scenario: Restore the current geometry

- **WHEN** the composer changes local zoom, undoes a meter edit or reopens a project
- **THEN** the guides agree with the current snap settings and geometry
- **AND** drawing, scrolling and cancelling a drag add no history entry and preserve selection, focus and saved state

#### Scenario: Use a guide on a fractional pixel

- **WHEN** a create, paste or Clips drop lands on the device-pixel edge of its nearest visible subdivision
- **THEN** rounding through the scroll offset and axis does not move the destination one interval early
- **AND** positions between guides retain floor snapping including suppressed dense subdivisions

### Requirement: Arrange selected Track clips and objects

The timeline SHALL offer the applicable Track arrangement commands on either selected entry kind. It SHALL preserve the full selection and issue a single validated command for the captured targets.

#### Scenario: Arrange from either selected entry

- **WHEN** a composer opens the context menu on a selected Track AudioClip or SoundObject in a mixed Track selection
- **THEN** both offer Follow the Leader, Reverse, Align Left, Align Center, Align Right and Shift
- **AND** clip-incompatible commands including objective measurement and grouping cannot edit a subset

#### Scenario: Cancel or supersede Shift

- **WHEN** a Shift dialog is cancelled or its owning frame, revision, document or selection has changed before confirmation
- **THEN** the captured edit publishes nothing and cannot retarget another entry

#### Scenario: Select incompatible surfaces

- **WHEN** a selection spans Score and Track surfaces
- **THEN** arrangement commands are unavailable for the combined selection and cannot transform only the matching entries

#### Scenario: Preserve the inspector and effective timeline

- **WHEN** a Track transform invoked on one clip is undone after inspecting another clip
- **THEN** the prior inspector is restored and changing the inspected clip during a pending Shift gesture prevents a stale selection
- **AND** an applicable Global Score tempo edit and its undo or redo refresh displayed playback spans, waveform and fade geometry without changing authored positions or ruler snapping

### Requirement: Offer buffer replacement on compatible Track audio

The Track menu SHALL dispatch replacement against a captured same-document audio buffer and revision.

#### Scenario: Apply the captured command

- **WHEN** the clipboard changes after the menu opens
- **THEN** the stale command performs no edit and cannot consume a later clipboard

#### Scenario: Reject an incompatible target

- **WHEN** a selected SoundObject accompanies a Track AudioClip
- **THEN** audio replacement cannot replace only a subset and leaves the document and history intact

#### Scenario: Reject a foreign clipboard or stale inspector

- **WHEN** the copied audio belongs to another document or the inspected audio target changes before menu invocation
- **THEN** the desktop cannot submit the captured replacement

### Requirement: Authorized Score measurement worker

The desktop SHALL use existing project-scoped permissions and cancellation when measuring selected PolyObjects that require a runtime. Only an explicit duration action may initiate this work.

#### Scenario: Measure with current grants

- **WHEN** the owner requests objective duration for a selection that needs a host and pending edits settle successfully
- **THEN** use the authorized snapshot off the UI thread and submit a changed result once through the owning project history without starting a performer

#### Scenario: Unavailable or denied execution

- **WHEN** a required service is missing, refused or fails during generation
- **THEN** preserve all durations, report the failure and confer no new permission

#### Scenario: Discard a superseded reply

- **WHEN** the worker is cancelled or the owning session, document, revision, selection, frame, draft or grant changes before publication
- **THEN** discard the reply and retire the owned work without replacing other edits or reviving a closed editor

#### Scenario: Passive interaction

- **WHEN** a project opens, a menu checks eligibility, or history replays a measurement
- **THEN** no duration runtime starts and no permission is requested

### Requirement: Open a Pattern layer source in the Piano Roll editor

The desktop SHALL share the placed Piano Roll editing controls with a direct Pattern layer PianoRoll source and keep source editing independent of the outer trigger grid.

#### Scenario: Open from either context

- **WHEN** the composer chooses Edit Sound Object on the row header or Properties on an active or empty cell of that row
- **THEN** the existing Score Object Editor focuses the same source with its notes and settings without selecting an occurrence, enabling placement audition or leaving Delete targeted at a trigger

#### Scenario: Publish or cancel a note change

- **WHEN** a valid note gesture commits
- **THEN** the owning project receives one labeled undoable action and a running pass follows the existing playback reconciliation policy
- **AND** cancelling a subsequent gesture restores the committed projection without additional history

#### Scenario: Switch while editing

- **WHEN** an invalid field or active composition blocks navigation
- **THEN** the original editor retains its input and target
- **AND** after a successful switch, reorder, replacement or frame change a stale completion cannot edit either the previous source or its successor

### Requirement: Use the shared editor for a Clips bin PianoRoll

The desktop SHALL bind the existing Piano Roll controls to the selected Clips bin PianoRoll and keep editing, validation and undo with its owner. Merely opening the editor SHALL have no playback or script side effects.

#### Scenario: Route focus and changes

- **WHEN** composers open a roll using the Clips grid and edit the selected note
- **THEN** the editor takes keyboard focus, Delete acts on notes, Edit clip still reaches metadata and no launch is requested

#### Scenario: Guard local input and delayed work

- **WHEN** an invalid field or composition blocks navigation
- **THEN** the original editor retains its draft and focus
- **AND** after a successful switch or remount a delayed paste, blur or pointer release from the previous frame cannot mutate either owner

#### Scenario: Commit once and recover

- **WHEN** a composer completes a note drag and cancels a second one
- **THEN** one undoable change remains in the owning project, with one semantic history label and a refreshed committed projection
- **AND** Escape restores the committed geometry and consumes the event before transport handling

#### Scenario: Guard the form across project frames

- **WHEN** a Clips metadata or placement dialog holds a revision and the Piano Roll is detached
- **THEN** the form remains publishable while competing note edits, project history replay and nested ruler or scale controls are blocked
- **AND** dismissal restores the controls without erasing an existing draft or starting audio

#### Scenario: Reach a bin at maximum application zoom

- **WHEN** the wrapped Clips controls would fill the available panel height at 300%
- **THEN** both controls and bins remain scrollable and Enter on the scrolled bin reaches its own roll

### Requirement: Use the shared editor for a Blue Live cell PianoRoll

The desktop SHALL bind the existing Piano Roll controls to the selected Blue Live cell PianoRoll and keep editing, validation and undo with its owner. Merely opening the editor SHALL have no playback or script side effects.

#### Scenario: Route focus and changes

- **WHEN** composers choose Edit Piano Roll on a disabled cell and move a note with a trigger shortcut also assigned
- **THEN** only the note changes and the trigger selection, key bindings and enabled set stay unchanged

#### Scenario: Guard local input and delayed work

- **WHEN** an invalid field or composition blocks navigation
- **THEN** the original editor retains its draft and focus
- **AND** after a successful switch or remount a delayed paste, blur or pointer release from the previous frame cannot mutate either owner

#### Scenario: Commit once and recover

- **WHEN** a composer completes a note drag and cancels a second one
- **THEN** one undoable change remains in the owning project, with one semantic history label and a refreshed committed projection
- **AND** Escape restores the committed geometry and consumes the event before transport handling

#### Scenario: Reach the same cell after editing at high zoom

- **WHEN** Saved Sets or wrapped controls would fill a constrained pane
- **THEN** the Live grid remains reachable by scrolling and Edit Piano Roll appears beside Add SoundObject
- **AND** a context press on the already inspected cell settles a valid tuning draft before binding the menu, so a subsequent Disable remains a separate undoable action

### Requirement: Use the shared editor for a Project SoundObject PianoRoll

The desktop SHALL bind the existing Piano Roll controls to the selected Project SoundObject PianoRoll and keep editing, validation and undo with its owner. Merely opening the editor SHALL have no playback or script side effects.

#### Scenario: Route focus and changes

- **WHEN** composers edit notes in a project definition and park it alongside a dirty user item
- **THEN** returning restores only the project draft, local undo operates there and definition Save creates one project action without writing the user library

#### Scenario: Guard local input and delayed work

- **WHEN** an invalid field or composition blocks navigation
- **THEN** the original editor retains its draft and focus
- **AND** after a successful switch or remount a delayed paste, blur or pointer release from the previous frame cannot mutate either owner

#### Scenario: Commit once and recover

- **WHEN** a composer completes a note drag and cancels a second one
- **THEN** one undoable change remains in the local item draft, with no durable publication until Save
- **AND** Escape restores the committed geometry and consumes the event before transport handling

#### Scenario: Resolve an interrupted publication

- **WHEN** a pending shared definition save is blocked or fails during close
- **THEN** the transition stops with the unresolved draft recoverable
- **AND** only an accepted replacement advances project history and the project file requires its own successful save

### Requirement: Use the shared editor for a user library PianoRoll

The desktop SHALL bind the existing Piano Roll controls to the selected user library PianoRoll and keep editing, validation and undo with its owner. Merely opening the editor SHALL have no playback or script side effects.

#### Scenario: Route focus and changes

- **WHEN** composers park a dirty user roll beside a dirty shared definition then return to it and undo a note
- **THEN** the user item's own history changes, the definition's draft survives and project dirty state and undo availability stay exactly as before

#### Scenario: Guard local input and delayed work

- **WHEN** an invalid field or composition blocks navigation
- **THEN** the original editor retains its draft and focus
- **AND** after a successful switch or remount a delayed paste, blur or pointer release from the previous frame cannot mutate either owner

#### Scenario: Commit once and recover

- **WHEN** a composer completes a note drag and cancels a second one
- **THEN** one undoable change remains in the local item draft, with no durable publication until Save
- **AND** Escape restores the committed geometry and consumes the event before transport handling

#### Scenario: Resolve an interrupted publication

- **WHEN** a pending user item save is blocked or fails during close
- **THEN** the transition stops with the unresolved draft recoverable
- **AND** an uncertain result requires reconciliation before another write

### Requirement: Private opcode drafts in user library BlueSynthBuilder instruments

The Library Item Editor SHALL let the composer select existing embedded UDOs by occurrence, inspect their declarations, and edit code and comments independently of project UDOs and earlier transfers.

#### Scenario: Preserve draft ownership

- **WHEN** a composer edits two definitions, switches to a same-name item and returns
- **THEN** both changes and the selected definition remain with the first draft and the other item, project history, playback and saved library are unchanged
- **AND** an empty list offers no editable definition

#### Scenario: Save and transfer

- **WHEN** the composer saves a private edit with other pending instrument fields and independently inserts the saved item into Orchestra
- **THEN** the library advances once, reopening shows both edits and the new copy generates the changed opcode while earlier copies stay unchanged
- **AND** undoing the insertion leaves the library save intact

#### Scenario: Protect unresolved text

- **WHEN** a private-only draft encounters a competing write, failed reload, ambiguous receipt, cancelled close or obsolete callback
- **THEN** the editor protects unsaved work and does not overwrite another revision, retry an uncertain write automatically or clear a newer draft

#### Scenario: Resolve a parked private edit

- **WHEN** a parked private-only edit is resolved during shutdown
- **THEN** Save All includes it, Cancel retains it and explicit Discard leaves the stored item unchanged

### Requirement: Detached library instrument knob gestures

The Library Item Editor SHALL display a saved BlueSynthBuilder instrument's Interface alongside its text and private opcode tabs. A supported manually bound knob SHALL use the shared project control geometry and keep its reversible edits local to its item. Unsupported controls SHALL remain read-only.

#### Scenario: Edit a nested value with the pointer or keyboard

- **WHEN** a composer adjusts a supported knob in a nested group and accepts the gesture
- **THEN** the instrument draft reflects the value and one local undo restores the previous value
- **AND** project history, active audio, other drafts and the stored library item remain unchanged until an explicit action for that owner

#### Scenario: The active interface changes during a drag

- **WHEN** focus, zoom, host frame or item changes before release or the composer presses Escape
- **THEN** the preview is cancelled and a late release cannot commit to the old or new item

#### Scenario: Return to saved state

- **WHEN** Revert successfully reloads a knob draft
- **THEN** the Interface reflects its stored value and discards the obsolete local undo and redo entries

### Requirement: Private opcode drafts for user library effects

The Library Item Editor SHALL let composers open a saved user effect through Libraries, inspect its existing private UDO declarations and edit their bodies and comments independently of parent fields, project definitions and other library items.

#### Scenario: Edit one private definition

- **WHEN** a composer activates an effect from Libraries, selects the second of two identical declarations and changes its code
- **THEN** local undo and redo affect that body alone and the visible effect code editors offer effect-private completion without borrowing project UDOs
- **AND** selecting a same-name item and returning restores the pending text and selection without changing the project, playback or stored effect

#### Scenario: Save and reopen

- **WHEN** the composer saves a changed private body and comments with pending parent code and comments
- **THEN** the selected item advances one revision and reopening shows each change in its own field
- **AND** the other same-name effect and prior Mixer copies remain unchanged

#### Scenario: Protect private-only edits

- **WHEN** a competing revision blocks a private-only save and the composer cancels conflict resolution or close
- **THEN** the pending edit remains recoverable and the peer's stored effect remains intact
- **AND** explicit discard leaves the peer revision unchanged

#### Scenario: Retire obsolete editors

- **WHEN** the editor switches to an effect with no private definitions
- **THEN** the UDO view identifies the empty effect list and exposes no editable private field
- **AND** stale input and completion callbacks from the former item cannot affect the current draft

### Requirement: Manual knob drafts for user library effects

The Library Item Editor SHALL present the authored Interface of a saved user effect with controls and let the composer edit eligible manual knobs using the shared control surface. Other controls SHALL remain read-only. The editor SHALL keep pending values and their undo and redo local to that item.

#### Scenario: Switch between effects

- **WHEN** a composer adjusts a manual knob, undoes and redoes the change, switches to a same-name effect and returns to the parked draft
- **THEN** the original draft retains its pending value and the other effect remains unchanged
- **AND** cancelled previews and retired editor requests cannot change either draft or the project

#### Scenario: Publish a combined effect draft

- **WHEN** the composer saves a changed gain and private opcode body together against the current stored revision
- **THEN** the item advances one revision and reopening shows the new knob value, fixed binding value and private body
- **AND** the project, existing Mixer copies and playback remain unchanged

#### Scenario: Keep the existing text route

- **WHEN** a saved effect has no interface widgets
- **THEN** the editor keeps Code first and omits the empty Interface tab

### Requirement: User library drag readiness and independent Copy

The desktop SHALL give immediate feedback when dragging a user library item and SHALL resolve that gesture only once. Copy SHALL remain available for eligible saved items without waiting for hover. Neither operation SHALL block the UI on a storage read.

#### Scenario: Drag before the item is ready

- **WHEN** a composer starts dragging an item before its saved contents are available
- **THEN** the drag explains how to retry or use Copy and cannot insert anything even if the read finishes before release
- **AND** a new drag after a successful read can carry the named item to an eligible destination

#### Scenario: Return to an earlier row

- **WHEN** a composer hovers a first item, a second item and the first again while earlier reads are outstanding
- **THEN** an obsolete reply cannot replace the current preparation or supply the new gesture

#### Scenario: Copy while hovering elsewhere

- **WHEN** a composer requests Copy for an eligible item without a prepared payload and hovers another row
- **THEN** the panel shows progress and only the requested saved item can complete that Copy
- **AND** the completed independent copy survives a later refresh

#### Scenario: Cancel, supersede or fail a read

- **WHEN** the composer cancels a pending Copy with Escape, a newer clipboard action supersedes it or the read fails
- **THEN** the old request cannot publish late, expose an older local paste or overwrite the newer clipboard
- **AND** pending feedback clears and a current failure gives actionable guidance

#### Scenario: Invalidate a source

- **WHEN** the source becomes hidden, retires, loses its valid store or acquires a conflicting draft before publication
- **THEN** neither an invalidated drag nor an obsolete pending read can transfer the item
- **AND** the original, pending edits and project history remain intact

#### Scenario: Select a resource with an interactive preview

- **WHEN** selecting a library item reveals an instrument, effect or note editor alongside the focused tree
- **THEN** Copy and row navigation remain available to the tree until focus moves to the editor

#### Scenario: Stop a gesture or encounter another writer

- **WHEN** Escape cancels an in-progress library drag or Blue learns of a change to its backing store before drop or pending Copy completes
- **THEN** no obsolete transfer can publish and a completed independent copy remains usable

#### Scenario: Insert a disabled effect from the library

- **WHEN** a saved user effect has a disabled flag
- **THEN** dragging it to a Mixer insert enables it just like library Paste
- **AND** copying an existing project insert by dragging preserves its authored bypass state

### Requirement: Test a detached user GenericScore draft

The Library Item Editor SHALL offer Test for an editable user GenericScore source, including Cmd/Ctrl+T while its code has focus. It SHALL validate the current draft and generate score text in a disposable document without accessing project execution grants, external runtimes or audio. Test SHALL leave saved items, pending edits, active project history and playback unchanged. Each editor SHALL run at most one generator at a time and retain at most one current waiting Test.

#### Scenario: Inspect unsaved notes

- **WHEN** a composer changes the source and duration of a saved GenericScore and chooses Test before saving
- **THEN** Generated Score shows the result of the pending fields at beat zero, independent of the stored start and current project
- **AND** dismissing the result restores editing focus and leaves the draft available

#### Scenario: Correct an invalid field

- **WHEN** a pending field fails validation or score generation fails
- **THEN** the editor presents the current diagnostic and preserves the input for correction without using an older result

#### Scenario: Retire a request

- **WHEN** the composer cancels, edits the input or switches items before Test completes
- **THEN** neither success nor failure from the old request can open a dialog, steal focus or cancel a newer request
- **AND** unfinished input composition and competing prompts prevent a new Test from starting

#### Scenario: Protect other editors

- **WHEN** a composer requests Test with an unfinished Pattern field in the same frame
- **THEN** presenting and dismissing Generated Score preserves that draft, project history, redo and playback
- **AND** a competing prompt in another project frame or an editor hidden by dock zoom prevents presentation
- **AND** when opening the result could publish or discard an unrelated pending field such as a Mixer level, Test explains the conflict and preserves input focus

#### Scenario: Test successive edits while a cancelled generator drains

- **WHEN** a composer changes the draft and requests Test repeatedly before an earlier generation finishes
- **THEN** only the latest still-valid waiting Test starts after that generation finishes
- **AND** cancelling, editing or closing before the waiting request starts prevents that generation and leaves no stale dialog

### Requirement: Common voice controls for user library BlueX7 instruments

The Library Item Editor SHALL expose Algorithm, signed Key Transpose in semitones and Feedback for existing user BlueX7 instruments. It SHALL keep automated values unavailable for editing and own each pending voice independently of project history and playback.

#### Scenario: Return to a parked voice

- **WHEN** a composer changes the controls, switches to a same-name item and returns
- **THEN** the pending settings belong only to the original item and stale callbacks cannot change either draft
- **AND** Revert restores that item’s saved values without changing the project

#### Scenario: Publish one revision

- **WHEN** the composer saves Algorithm 5, Key Transpose +12, Feedback 2 and changed comments together
- **THEN** one library revision stores Algorithm 5, transpose 36, Feedback 2 and the comments and reopening displays 12 semitones above the original pitch
- **AND** a sibling, previous Orchestra copies and active playback remain unchanged

#### Scenario: Recover an unsaved edit

- **WHEN** field validation fails or the stored revision conflicts
- **THEN** the draft remains available for correction or reconciliation and the editor does not overwrite the newer item

#### Scenario: Retain keyboard ownership and the scrolled field

- **WHEN** a composer selects Algorithm from a tree preview and immediately uses Cmd/Ctrl+S
- **THEN** the edit goes to the library item and the project stays unchanged
- **AND** correcting and saving a scrolled Feedback field at 300% zoom preserves the visible field and its focus

### Requirement: Apply an instrument body while controlling its gain

An eligible scheduled BlueSynthBuilder with one fixed knob binding and a confirmed manual writer SHALL keep Apply to Audio and live control independently available on the same performance.

#### Scenario: Adjust gain with pending source

- **WHEN** a composer adjusts, cancels or undoes a knob change while edited instrument code is pending
- **THEN** the knob follows its normal preview, restoration and history rules without publishing the code or changing the acknowledged body
- **AND** only explicit Apply to Audio can replace the definition for later notes in this pass

#### Scenario: Interleave an Apply with control edits

- **WHEN** the composer applies eligible code after a committed gain edit and adjusts the gain again during publication
- **THEN** the latest confirmed gain stays effective and a body receipt cannot overwrite the knob or clear a newer draft
- **AND** source approval, refusal or rollback adds no project edit

#### Scenario: Retire a pass or lose eligibility

- **WHEN** the performer is retired, the assignment is replaced or a binding is no longer compatible
- **THEN** a stale Apply or knob reply cannot mutate the new owner or report a new body as sounding
- **AND** an ineligible pass explains Next Play while retaining supported control behavior

### Requirement: Live meter recovery and audio correspondence

The desktop SHALL preserve the most recent accepted meter sequence within a playback pass across invalid readings. It SHALL discard the faulty readings and accumulated peaks independently of audio transport. A shared Scheduled Score's active Master meters SHALL reflect the signal delivered to each corresponding output through live fader edits and their reversal.

#### Scenario: Fault followed by delayed readings

- **WHEN** a shared observation supplies a wrong lane count after a valid window and then delayed windows at or below the last accepted sequence
- **THEN** the readings remain unavailable without stopping playback or retaining old peaks
- **AND** a later valid sequence restores metering even if a defect was reported in the same observation

#### Scenario: Recovery before the display polls

- **WHEN** a clip was displayed and a defect followed by a quieter valid reading occurs before the next display poll
- **THEN** the recovered reading immediately replaces the previous RMS, numeric maximum, peak hold and clip latch
- **AND** subsequent readings retain fresh holds and respect any explicit strip clear through the recovered sequence

#### Scenario: Held note through a level edit and undo

- **WHEN** a metered shared Scheduled Score holds a stereo note while its source fader is lowered and the change undone
- **THEN** the same pass continues sounding and both source peak levels follow the gain
- **AND** the settled Master peak and RMS of each lane agree with that output's captured audio before, during and after the edit

#### Scenario: Retired pass after Stop

- **WHEN** a Score stops and is replayed
- **THEN** the retired pass's readings and peak-clear requests cannot affect the replay, which has an independent sequence

### Requirement: Track waveform source cursor and downbeat

The selected Track AudioClip editor SHALL let a composer inspect an authorized waveform in source frames and seconds independently of edits, and commit an eligible source start explicitly.

#### Scenario: Locate a frame without trimming

- **WHEN** a composer clicks the plot away from a handle and moves the focused cursor with Left or Right
- **THEN** the readout and source line follow the observed sample grid through zoom and pan without changing history
- **AND** a slip, fade or trim gesture retains its existing ownership and cancellation rules

#### Scenario: Apply a downbeat

- **WHEN** the composer invokes Set Downbeat or focused D at a valid new frame
- **THEN** one reversible typed source edit preserves the opposite authored endpoint or the implicit loop and its duration

#### Scenario: Reject a stale cursor

- **WHEN** the waveform observation, document revision or owning selection changes, or a draft conflicts
- **THEN** the old action cannot trim a replacement or discard pending work

### Requirement: Frozen Score waveform overlays

Blue SHALL offer an authorized, bounded waveform preview of the active Frozen wrapper's recording without changing the project or consulting its private original.

#### Scenario: View a Frozen recording

- **WHEN** a matching mono or stereo WAV is available under the project audio grant
- **THEN** draw its channel peaks inside the placement at the current zoom, starting at source zero and clipping at the earlier of the recording or placement end
- **AND** preserve selection, authored color, label, input and Unfreeze behavior even without any Track

#### Scenario: Recover a missing or replaced recording

- **WHEN** the recording is unavailable or has incompatible channels
- **THEN** keep the placement usable without misleading peaks
- **AND** allow a single authorized placement to refresh an external replacement without adding history

#### Scenario: Supersede the observation

- **WHEN** a refresh, repair, grant change, Unfreeze, history transition or project replacement retires a waveform request
- **THEN** a stale reply cannot repopulate the current preview or change saved data

### Requirement: Sequential Freeze progress and cancellation

A desktop Freeze operation that renders audio SHALL report ordered per-object progress and keep the batch cancellable before publication.

#### Scenario: Prepare the next object

- **WHEN** a selection advances from one staged recording to another object
- **THEN** the dialog identifies the active ordinal and total, action and object, distinguishes staged from queued items and clears the previous render time
- **AND** restore items need no render and no item reports success before the project accepts the batch

#### Scenario: Cancel while a worker is active

- **WHEN** the user cancels before publication with one or more items staged
- **THEN** the worker retires without committing project history or publishing the batch, preserving existing and replacement media
- **AND** the dialog distinguishes pending cancellation from the terminal result and can close after retirement

#### Scenario: Resolve the selection together

- **WHEN** the worker returns a complete batch
- **THEN** only the original authorized selection can publish a single reversible edit and display all rows as complete
- **AND** a rejection or stale result leaves no rows marked successful

### Requirement: Score TrackerObject Freeze command

The Score menu SHALL expose Freeze for eligible TrackerObjects using the same project-owned batch and explicit media authorization as other eligible sources.

#### Scenario: Return to the tracker

- **WHEN** a composer freezes a selected grid and undoes the edit
- **THEN** the original placement and grid are available to the editor again with the prior dirty state

#### Scenario: Reject invalid generation

- **WHEN** a selected grid cannot generate a valid render
- **THEN** the batch leaves authored data and existing media unchanged

### Requirement: Multiple audio Tracks in Clips

Player SHALL launch eligible audio Tracks on one shared clock and allow a Track to be stopped independently.

#### Scenario: Stereo scene and replay

- **WHEN** the composer launches two looping stereo Tracks, stops one, stops all and starts a fresh authorized run
- **THEN** both excerpts start together, each repeats on its own period, the other Track continues through the first Stop, Stop All restores silence and replay uses the current recordings

### Requirement: Launch mixed Clips on one clock

Player SHALL run an eligible mixed scene in one managed audio session with independent Track Stop and shared retirement.

#### Scenario: Mixed repeat and replay

- **WHEN** the user launches a looping instrument with two audio Tracks, stops the instrument and then stops the scene
- **THEN** all three start together, the recordings continue through the instrument Stop, global Stop restores silence and a fresh authorized run can replay the scene

### Requirement: Private Machine playback in Clips

The managed Clips run SHALL keep separate private Audio Machine voices for eligible bins, including when display names match.

#### Scenario: Repetition and retirement

- **WHEN** two such loops sound together, one Track is stopped and the composer then stops all clips
- **THEN** both repeat their own sound, the second continues independently through the first Stop and both fall silent after Stop All

#### Scenario: Edit during playback

- **WHEN** a private bin changes while the original startup is active
- **THEN** refresh refuses that changed bin with a restart notice without replacing the active voice or blocking eligible sibling updates
- **AND** a fresh launch after retirement uses the current instrument body

#### Scenario: Managed input cannot claim a private number

- **WHEN** Blue Live or MIDI targets a private voice by number, fractional instance or numeric string during a Clips run
- **THEN** the queue rejects the entire batch before any note is admitted and still accepts installed Orchestra and Track targets

#### Scenario: Replace a private bin and edit a sibling

- **WHEN** a paste replaces a private bin with a new identity while a public sibling changes
- **THEN** only the sibling receives new events and undo restores the original private binding
- **AND** redo keeps the replacement pending until a fresh launch compiles its own body

### Requirement: Consume previous launcher controls before dispatch

The Clips worker SHALL observe command retirement before it releases queued launch, Stop, Return and cancellation actions. It SHALL compare affected Track activations before allowing a delayed job to alter deferred work.

#### Scenario: Fast Stop during an unobserved relaunch

- **WHEN** a Stop naming the previous activation arrives while a same-instance relaunch awaits native consumption
- **THEN** the worker retains the job until consumption and cancels the stale Stop without silencing the relaunched voice

#### Scenario: Unrelated quantized reservation

- **WHEN** a pending launch on another Track has been consumed but awaits its crossing
- **THEN** a valid scoped Stop and ticket-based cancellation remain available without waiting for that crossing

#### Scenario: A responsive peer stops consuming commands

- **WHEN** successful IPC polls keep showing an unretired command beyond the configured request timeout
- **THEN** the launcher retires the untrustworthy pass instead of leaving queued controls blocked indefinitely

### Requirement: Refresh a numeric loop alongside recordings

The desktop SHALL coalesce eligible synth loop changes, undo and redo during established mixed playback, retaining the last good version on refusal.

#### Scenario: Edit and stop

- **WHEN** a composer changes a looping synth note while two recordings play
- **THEN** the current cycle finishes before the accepted change sounds at repeat, both recordings continue and Stop retires pending work

#### Scenario: Blue Live changes during a mixed pass

- **WHEN** a composer adds a Blue Live cell, changes and undoes a mixed loop note and then undoes the cell addition
- **THEN** earlier prepared results are superseded and the waiting notice clears as soon as the compatible graph is restored

### Requirement: Defer refresh during pending Clips crossings

The desktop SHALL keep only the latest eligible refresh while any accepted command awaits its crossing on a refreshable graph, including synth-only and private Machine passes.

#### Scenario: Pending Track on another loop

- **WHEN** the composer edits a loop while a different Track awaits a quantized relaunch or Return to Score
- **THEN** the worker continues serving Stop and cancellation, observes the command outcome and retries the latest eligible update after pending Tracks clear

### Requirement: Return a private Machine bin to literal Score notes

A Clips-first run SHALL permit Join Score and a quantized Return to an eligible root Track Machine in the same managed session.

#### Scenario: Cancel then return

- **WHEN** a composer launches a private Machine loop, joins the Score, cancels its queued bar Return and later returns that Track at a bar boundary
- **THEN** the override sounds through the cancelled crossing, its Score notes replace it at the accepted crossing and the other Track continues on the same clock
- **AND** the held sibling retains phase across the crossing and the following bar plays the next Score phrase

### Requirement: Check Playback for a selected scene or occupied cell

Blue SHALL offer Check Playback for a selected scene or occupied cell while transport is idle.

#### Scenario: Scoped workspace action

- **WHEN** the composer chooses Check Playback for an occupied cell or scene while playback is idle
- **THEN** Blue SHALL report the selected target’s native launcher compatibility without starting audio
- **AND** Blue SHALL discard a superseded result when its document, selection or frame changes

#### Scenario: Read the result in a constrained window

- **WHEN** a supported clip passes the check in a 900 × 650 content area at 120% zoom with the default layout
- **THEN** Output identifies the target and displays short separate lines for the check result and outstanding launch work
- **AND** the wrapped Score control stays visible above the grid without changing the document or transport

### Requirement: Edit scripted Blue Live cells

Blue SHALL edit scripted Blue Live cells.

#### Scenario: Scoped workspace action

- **WHEN** the composer chooses to select an existing Python, JavaScript, or Clojure cell and Apply its source draft
- **THEN** Blue SHALL store the new source as one undoable edit and retain the existing authorization state
- **AND** Blue SHALL preserve the earlier source on cancellation, stale selection or undo

#### Scenario: Keep draft actions reachable

- **WHEN** a composer edits a disabled script cell at 120% zoom in a 900 × 650 default window
- **THEN** both Apply and Close remain visible beneath the source without covering the selected cell
- **AND** when a higher zoom cannot fit all content, scrolling reaches both commands without changing or submitting the draft

### Requirement: Edit a Blue Live cell in the shared Pattern editor

The desktop SHALL offer the shared Pattern editor for direct PatternObject cells, including disabled cells, without starting playback, changing enablement or granting access to placement-only Test.

#### Scenario: Choose editing independently of performance

- **WHEN** a composer clicks a Pattern cell and uses Enter, Space or Edit Pattern
- **THEN** selection stays in Live Space until the explicit reveal focuses the owning editor frame
- **AND** a double-click still toggles enablement independently

#### Scenario: Leave a row safely

- **WHEN** an unfinished row text composition blocks a switch to another cell
- **THEN** the original editor and draft remain recoverable
- **AND** old callbacks cannot publish after a successful switch

#### Scenario: Hear the next preparation

- **WHEN** a composer finishes a paint stroke and cancels another
- **THEN** the next preparation sees one reversible change and accepted input keeps its original playback

#### Scenario: Trigger while editing a row

- **WHEN** a composer clicks Trigger Selected or Trigger with an edited Live Pattern score still focused
- **THEN** the desktop commits the draft once before preparing the requested batch for the same project and audio run
- **AND** unfinished composition, invalid dimensions or a rejected edit keep their draft and prevent the trigger
- **AND** an equivalent valid dimension such as 04 for four beats allows triggering without a history entry or a change of revision

#### Scenario: Relocate a cell

- **WHEN** an insertion or its undo or redo shifts the inspected cell
- **THEN** the selected Pattern row follows the surviving Live object ID
- **AND** replies bound to the previous location and revision cannot edit the relocated object

#### Scenario: Stop before a focused draft is submitted

- **WHEN** Stop arrives before the deferred trigger can apply its row edit, even with the same powered input available
- **THEN** the pending request neither applies the edit nor submits notes
- **AND** a newer manual trigger supersedes an earlier deferred request

### Requirement: Keep Live recording repair separate from trigger admission

The desktop SHALL offer normal folder consent and Missing Audio Assets for stored Live media. It MUST reject unsupported recording triggers without running scripts, submitting sibling notes, starting a second performer or arming Repeat.

#### Scenario: Repair after declining access

- **WHEN** only a disabled Live cell references a missing file and the composer declines folder access
- **THEN** no grant or edit is made and a later manual repair can use a separately chosen folder without authorizing scripts

#### Scenario: An unsupported batch leaves the powered session usable

- **WHEN** a composer triggers or attempts to repeat an enabled batch containing a recording
- **THEN** the unsupported source is identified without asking for script access or submitting the batch
- **AND** a subsequent explicit Trigger Selected on an eligible sibling can sound through the same powered session

### Requirement: Pending performance admission before selection audition

A parked Project Audio session SHALL refuse a new selection audition or separate handoff while Blue Live has a wanted preparation or armed repeat, or a Score or Clips transport request awaits confirmation. The desktop SHALL recheck ownership after separate audition consent and protect accepted handoffs from new Blue Live preparation.

#### Scenario: A trigger is preparing

- **WHEN** the composer triggers a Blue Live cell before a separate audition confirmation returns and its batch is still preparing
- **THEN** the confirmation cannot surrender Project Audio or cancel the trigger

#### Scenario: A launch has no receipt

- **WHEN** the latest observation is parked but a Score or Scene start has been submitted
- **THEN** a previously captured audition request cannot reserve the same performer during that transition
- **AND** a rejected start allows fresh audition admission if the session remains idle

#### Scenario: A handoff is being decided

- **WHEN** a separate audition has requested release of Project Audio and the worker has yet to confirm release
- **THEN** new Blue Live trigger and repeat preparation cannot start and Repeat cannot change project history even if the input port disappears
- **AND** after a refusal the temporary wait notice clears before a fresh trigger can use the original input run without replaying blocked work

#### Scenario: Stop during separate audition release

- **WHEN** the engine still reports a parked session and the composer stops transport while a separate audition release is outstanding
- **THEN** Stop revokes the reservation and a delayed approval cannot start an audition or restore audio
- **AND** Stop on an idle parked session without a reservation keeps Project Audio powered

### Requirement: Reveal keyboard focus in the Pattern editor

When the shared Pattern editor overflows its dock, Blue SHALL reveal the newly focused input without editing the document or changing split preferences.

#### Scenario: Move between the score and upper editor

- **WHEN** a composer navigates to the row score by keyboard in a short dock and returns to the upper editor
- **THEN** the active input is visible after each move
- **AND** the selected cell and authored data stay unchanged

#### Scenario: Keep manual control

- **WHEN** the composer scrolls the viewport without changing focus
- **THEN** ordinary redraws do not undo that scroll

#### Scenario: Navigate in a narrow detached frame

- **WHEN** keyboard navigation reaches an offscreen field in a horizontally scrolled editor
- **THEN** the visible area includes that field, or its caret on any axis where the field cannot fit
- **AND** changing focus leaves the other axis alone when its target is already in view

### Requirement: Verify reviewed examples through desktop playback and render

Desktop compatibility checks SHALL distinguish generation, performed audio and rendered audio on an original project from those on its saved edited copy. Native audio checks MUST be opt-in, limited to individually reviewed digests and isolated from real devices and user projects.

#### Scenario: An original and an edited copy both perform

- **WHEN** the desktop check opens a reviewed example and later reopens its saved Master level edit
- **THEN** each version independently exhibits playback progress, Stop, replay and non-silent stereo null capture at the authored realtime rate
- **AND** both published WAVs carry measured stereo signal at the requested disk rate, with preserved duration and the expected gain change after the edit

#### Scenario: A case no longer matches review

- **WHEN** the input or manifest source digest differs from its pin, the exact package path is missing or duplicated, or the record contains a diagnostic or lacks either valid profile hash
- **THEN** the check rejects it before opening a project or starting any performer

### Requirement: Freeze permission preflight

For each valid Freeze attempt the desktop SHALL isolate each render target once during permission preflight and use the union of required script kinds for authorization and job revocation tracking.

#### Scenario: A selection includes both actions

- **WHEN** a batch includes Freeze and Unfreeze
- **THEN** only Freeze targets contribute script requirements
- **AND** failure to isolate any render target stops the batch before prompting or starting work

#### Scenario: Permission is delayed or withdrawn

- **WHEN** a script prompt interrupts Freeze
- **THEN** cancellation or a stale request starts no worker
- **AND** a current continuation repeats preflight and records the permissions exercised with the resolved host
- **AND** revoking an exercised permission before publication prevents committing the batch

### Requirement: Reorder a ringing effect during Score playback

Blue SHALL keep a qualified stateful stereo Master Post effect sounding through a move and its Undo and Redo during an ordinary Score performance. A rejected live order MUST leave the confirmed processors intact. A late result MUST NOT affect another run.

#### Scenario: Move while echoes remain

- **WHEN** a composer uses a Mixer move command on a ringing delay next to a gain
- **THEN** its tail follows the new path once at the first ready processing boundary without restarting the delay, transport or sustained notes
- **AND** one history action preserves the selected identity, controls and bindings
- **AND** each discontinuous move, Undo or Redo receives one sample-linear 10 ms Master correction without reprocessing the old route

#### Scenario: Return to the saved order

- **WHEN** a composer undoes to the saved order and redoes the move during playback
- **THEN** the history and dirty state follow each gesture while the processors retain their evolving audio state
- **AND** a fresh playback after saving and reopening starts with the saved order and fresh processor state

#### Scenario: Race a refused move with a newer request

- **WHEN** the session refuses an order or loses the acknowledgement while the composer undoes or stops playback
- **THEN** the project keeps its latest authored state and Blue reconciles the actual audible order before further publication
- **AND** a stale result cannot advance the new order or consume a later performance

### Requirement: Reject partial live effect transfers

A session MUST preserve the acknowledged Master Post rack when a still-existing effect has moved to a chain the session cannot adopt. Blue SHALL report the deferred rack and continue to handle independently admissible controls.

#### Scenario: A refused removal precedes a move

- **WHEN** a requested removal never sounds and the same effect moves to another strip after Undo
- **THEN** a later routing update cannot remove just the original sounding processor
- **AND** sibling rack bypass changes wait for a compatible rack or a new Play

### Requirement: Position-aware internal Mixer moves

The desktop Mixer SHALL move an existing effect or Send by stable entry identity within or between compatible strips and taps, by pointer and keyboard. It SHALL preserve controls, automation and the owning editor. A committed move SHALL be one reversible project action, selecting and revealing the entry in its destination chain.

#### Scenario: Drop before or after a row

- **WHEN** the composer drags an existing entry over either half of a row, including a Send
- **THEN** an insertion indicator identifies the slot and release moves the same entry there, adjusting for same-chain removal exactly once. Dropping on unoccupied chain space appends, including in an empty chain

#### Scenario: Choose an exact position without dragging

- **WHEN** the composer invokes Move Effect or Move Send by menu or Alt+M
- **THEN** the desktop offers chain and position choices with unavailable Send destinations explained. Push commands and Alt+Arrow remain available. A successful move focuses the destination and Undo and Redo preserve the entry identity

#### Scenario: Refuse a stale or unsafe move

- **WHEN** the composer cancels, drops adjacent to the unchanged position, leaves the owning frame, changes the document or revision, targets another project or requests a forbidden route
- **THEN** no move or fallback copy occurs. Existing drafts and history remain available and a rejected route cannot detach the source

#### Scenario: Keep library transfers independent

- **WHEN** the composer drops a library effect into a chain or transfers a project effect to the library
- **THEN** the transfer remains an independent copy and does not move a project entry

### Requirement: Confirm a private gain body during playback

The desktop MUST treat a confirmed qualified private gain UDO edit on Master Post or on a supported dynamically installed tap as one reversible Mixer change while retaining the healthy running pass.

#### Scenario: Stage, cancel and confirm

- **WHEN** the composer edits the UDO body in Edit Effect Definition
- **THEN** staging and Cancel leave the project and sound unchanged
- **AND** OK publishes one change and Undo and Redo follow the same effect identity

#### Scenario: Preserve the held voice

- **WHEN** a confirmed body changes the supported attenuation during one held voice
- **THEN** the same pass adopts the gain while preserving phase
- **AND** a refused edit leaves the last confirmed sound intact and permits a later valid change

### Requirement: Confirmed effect automation handoff

The desktop SHALL distinguish control ownership in a running rack from eligibility to install a replacement. It MUST track a curve deletion and the subsequent held value independently.

#### Scenario: Assign a warm knob to automation

- **WHEN** a single automation edit assigns an existing supported Master Post knob
- **THEN** an earlier manual preview loses authority
- **AND** the loss of permission to replace that rack alone does not report that the accepted automation waits for Play

#### Scenario: Delete succeeds but holding a value fails

- **WHEN** the engine deletes a curve and then refuses the new held value
- **THEN** the pass does not claim a known level or let manual controls take over
- **AND** it cannot seed a repeat or reopen a protected path using an unconfirmed level
- **AND** a new explicit change can confirm the value without a duplicate deletion

#### Scenario: Reject release of automation

- **WHEN** Undo returns the project to manual control but the engine refuses removal of the installed curve
- **THEN** that curve stays authoritative in the engine and no manual preview or committed knob value is sent over it
- **AND** Blue reports deferred delivery

#### Scenario: Confirm a correction while muted

- **WHEN** a fixed unmute is waiting only for a refused gain and the corrected hold is acknowledged
- **THEN** the gain is applied before the pending unmute without waiting for an unrelated gesture
- **AND** an unconfirmed manual fallback or transient preview cannot qualify that opening or seed repeat

#### Scenario: Restore a competing preview

- **WHEN** an automation point correction succeeds while restoring a louder fader preview is still refused
- **THEN** a withheld opening remains closed until a successful restore of the committed level
- **AND** an active reroute around a muted bus or across a fader cannot bypass that protection

### Requirement: Retained assignment feedback in a routed Score

During ordinary routed Score playback, Blue SHALL distinguish an instrument assignment change that waits for the next Play from a write to an already sounding strip. The composer MUST be told that held and later Score notes continue using the compiled assignments.

#### Scenario: Renumber or disable an instrument while a note is held

- **WHEN** the instrument number or enabled flag changes in the project during a healthy routed Score pass
- **THEN** Blue explains that the change waits for the next Play and the same pass continues with its original assignment for the held note and later compiled attacks
- **AND** Undo back to the compiled project restores its strip identity and clears the obsolete notice

#### Scenario: A new instrument takes the removed instrument's number

- **WHEN** an assignment is removed and a new assignment takes its old number before another compiled attack
- **THEN** the new strip cannot control the old voice or its later attack
- **AND** after Undo restores the original strip, its mute and release control the sounding owner without restarting playback

#### Scenario: Edit only the instrument name

- **WHEN** the composer renames the instrument without changing its assignment
- **THEN** the rename does not trigger the retained assignment notice

### Requirement: Two-tap control and meter attribution

Blue SHALL keep stereo Mixer controls and meters attached to their original strip identities when processing order differs from strip order.

#### Scenario: Trim and reroute a source with Pre and Post Sends

- **WHEN** a routed Score previews and cancels a source level, commits another, mutes, restores via history and changes output
- **THEN** the Pre Send remains independent of level, the direct and Post levels follow the source and mute closes all outgoing paths
- **AND** the original Master and Subchannel meter identities report the resulting signals without a new pass or a stale preview write

#### Scenario: Pan a Subchannel processed before or after its visible neighbor

- **WHEN** an ordinary stereo Score with fixed routes changes a Subchannel's pan mode, law, boost, mute and level
- **THEN** the correct compiled panner responds while the direct source stays unchanged and both stereo Master lanes agree with the corresponding metered mix

### Requirement: Shared Mixer and managed voice acceptance

For an eligible stereo launcher project the desktop SHALL preserve a held Clip and independent managed input ownership through a Score join, selective Track return and supported Mixer edits. Audio acceptance MUST compare actual output with expected levels and timing separately from control or UI observations.

#### Scenario: Return one Track and change a shared Subchannel level

- **WHEN** two looping Clips are playing under a held MIDI note, Score joins, one Track returns to Score and the composer adjusts a Subchannel fader with rapid Undo and Redo
- **THEN** the same managed MIDI lease remains active and the held note stays audible through join and selective return
- **AND** the held Clip remains on its original phase and only the intended Subchannel contribution changes
- **AND** the joined Score, supported Blue Live note, MIDI and preview voices follow their shared instrument fader and Undo without changing the held Clip level

#### Scenario: Release only the intended owners

- **WHEN** preview ends, All Notes Off is issued and Stop All Clips follows
- **THEN** preview release preserves the other voices, All Notes Off retires managed input without ending Score or Clips and Stop All Clips preserves Score
- **AND** an earlier input lease cannot start another note

#### Scenario: Reject an obsolete or foreign trigger

- **WHEN** the input port receives a Blue Live batch from a different document or an obsolete project revision over held Clips and a preview
- **THEN** neither batch sounds and the existing voices continue
- **AND** a current trigger sounds once without replacing the active session

#### Scenario: MIDI device termination during Clips

- **WHEN** a MIDI endpoint disconnects or the device loop receives more held presses than it can track
- **THEN** the loop releases the voices it owns and leaves the existing Clips and independent preview sounding
- **AND** the managed input port remains available for a new explicit connection

#### Scenario: Park and power off

- **WHEN** the composer stops an explicitly powered transport, makes a supported idle fader edit and replays without pending structural changes
- **THEN** the parked session supports managed input and the replayed Score reflects that edit
- **AND** a fresh Disk render after saving and reloading the document reflects the same Score level and Power off retires the input lease and releases the worker generation fence

#### Scenario: Launch on demand

- **WHEN** the composer edits a fader with audio off, launches Clips without holding power and stops the resulting performance
- **THEN** the edit alone starts no performance, the Clips use the current gain and Stop releases the automatic owner
- **AND** immediate Redo leaves audio off, the worker generation fence releases and the stale input lease rejects new notes

### Requirement: Audible Master Post library and writer delivery

For a qualified stereo Score the desktop SHALL keep the same performance while adopting an eligible delay from the Effects Library or handing an installed gain to automation and back. Verification MUST distinguish audible results from project changes and engine acknowledgements.

#### Scenario: Transfer a delay into an empty chain during Play

- **WHEN** the composer drags a supported delay from the user library into Master Post, undoes it and redoes it while the Score sounds
- **THEN** the same pass records separate adoptions, both channels contain the first echo after each insertion and the dry signal returns on removal
- **AND** Redo restores the project identity while a separate transfer after Undo gets a fresh identity

#### Scenario: A bound gain changes writers

- **WHEN** the composer previews an installed manual gain, assigns automation, changes its value and returns to manual control using history
- **THEN** both channels follow the current writer on the same pass
- **AND** the former preview cannot retake control and a new manual edit and Undo are audible

### Requirement: Reconcile qualified Subchannel removal during Play

The desktop SHALL distinguish a pending live fallback from retaining the last acknowledged graph, even when two projected graphs look alike.

#### Scenario: Edit and reverse a running removal

- **WHEN** a compatible Subchannel is removed during playback
- **THEN** the desktop attempts live adoption without requiring replay and keeps the document edit undoable
- **AND** Undo and Redo use the current owner and revision

#### Scenario: Preserve a refused path

- **WHEN** the last confirmed audio does not permit the requested opening
- **THEN** feedback distinguishes deferred or refused delivery and the previous routing stays in use
- **AND** a later unrelated gesture does not bypass the refusal

### Requirement: Edit live Score topology from the Mixer

The workbench SHALL use the dynamic routing companion on qualified regular stereo Score passes starting without Subchannels or Sends. It MUST keep existing channel writers, pending controls, delivery failure reporting and project history independent of run-local bus identities.

#### Scenario: Build a Subchannel during playback

- **WHEN** a composer adds a Subchannel, chooses its level and directs an existing source or a new Send to it
- **THEN** the active pass receives the qualified paths, including subsequent Send moves and copies, without a false replay notice
- **AND** Undo and Redo restore the authored commands and reconcile audio using current ownership

#### Scenario: Unsupported or overtaken edit

- **WHEN** a pass lacks the companion, the new mix is incompatible, or delivery is refused
- **THEN** the authored edit stays undoable, prior sound is protected and the desktop distinguishes deferred or failed delivery
- **AND** stale results cannot authorize the next edit or send a preview to another owner

### Requirement: Preview the acknowledged Subchannel or Send

During an eligible stereo Score pass the desktop SHALL route transient Subchannel and Send previews through the current confirmed control binding. Only the authored edit SHALL enter project history.

#### Scenario: Preview then commit or cancel

- **WHEN** a composer drags the level of a new Subchannel or Send amount after admission
- **THEN** a preview reaches that control and cancellation restores its sounding value
- **AND** a completed gesture commits once and follows normal undo and redo

#### Scenario: Overtaken gesture

- **WHEN** an owner is replaced, removed, refused or a run retires during a drag
- **THEN** pending previews cannot write to a reused address, later replay or unconfirmed graph
- **AND** delivery failure leaves the project recoverable

### Requirement: Show meters for acknowledged Subchannels added during playback

Mixer meters SHALL reflect measured output against the effective full-scale signal. A retired owner SHALL lose its current level and peak hold on removal or replacement.

#### Scenario: Keep unaffected meters

- **WHEN** an admitted Subchannel changes level and another is added or removed
- **THEN** original channel holds are retained and cleared only by the normal clear action or retirement
- **AND** new Subchannel results use only their own measured samples

### Requirement: Operate compiled panners on a routed Score

The desktop SHALL retain existing control and history behavior for compiled stereo panners when it chooses a dynamic Score companion.

#### Scenario: Author a Subchannel during a performance

- **WHEN** a composer operates an existing panner, edits a route and undoes or redoes a panner change
- **THEN** the held signal follows supported operations without restarting playback
- **AND** unsupported shapes and changes of the global enable setting retain an honest replay indication

### Requirement: Edit fresh Balance during playback

The workbench SHALL use the current committed Balance value for cancellation and the current owner for preview and history.

#### Scenario: Drag and restore a Subchannel

- **WHEN** the composer drags Balance, cancels, commits another value and undoes that edit
- **THEN** previews and commits follow the same sounding Subchannel and a cancelled gesture leaves no history entry
- **AND** unsupported fresh Stereo or Dual Pan targets wait for replay

### Requirement: Use Subchannel for the Mixer bus

The desktop SHALL identify a Mixer bus as a Subchannel whether it receives a strip's main output, a Send or both. It MAY call its use for parallel processing an effects return. This terminology SHALL NOT change authored names or serialized identities.

#### Scenario: Find and remove a Subchannel

- **WHEN** a composer uses Add Subchannel and opens the strip's removal command
- **THEN** visible and accessible names, history, confirmation and desktop diagnostics use Subchannel
- **AND** authored channel names remain intact, including names containing return or SubChannel

#### Scenario: Keep portable diagnostics stable

- **WHEN** the portable edit contract rejects an invalid destination
- **THEN** existing API error strings remain available to callers while desktop feedback uses the desktop name

### Requirement: Move a ringing delay between acknowledged chains

The desktop SHALL route a supported move of an already sounding private delay, including Undo and Redo, to its current strip, tap and position in the same Score pass. It SHALL NOT substitute an unrelated processor with an identical name or treat a refused placement as confirmed.

#### Scenario: Transfer and undo

- **WHEN** the composer moves a qualified Master Post delay onto a source, moves it across a Send or onto an eligible Subchannel, then undoes the move
- **THEN** the audio at each accepted position reflects the ordered chain without retriggering the source or replacing the retained processor
- **AND** a subsequent rejected position leaves the confirmed sound and history recoverable

### Requirement: Hear supported new inserts while editing a chain

The workbench SHALL use the dynamic companion on eligible empty stereo Mixer chains during ordinary Score playback. Commit, Undo and Redo SHALL route supported insertions, copies, changes of location, bypass and retirement to their current owner. Unsupported edits SHALL remain authored without implying audio adoption.

#### Scenario: Move an installed copy

- **WHEN** a supported processor is inserted, duplicated and moved to a Subchannel with a parallel Send
- **THEN** the output reflects each confirmed placement and the independent copy
- **AND** reversing the operations restores the prior levels with the same source sounding

#### Scenario: Preserve confirmed sound

- **WHEN** admission fails, publication is refused or a stale command completes
- **THEN** later changes do not misidentify the installed chain or silently replay an abandoned operation

### Requirement: Follow scheduled assignment retirement

On an eligible scheduled Score with a supported single GenericInstrument, Blue SHALL request retirement of the original assignment on clearing Use or removing it and request restoration when that same owner returns. A confirmed retirement MUST preserve existing releases, the original Mixer path and playback ownership. An incompatible or refused change MUST remain authored without being reported as applied. Ordinary routed Score playback retains its compiled-assignment fallback.

#### Scenario: Disable and undo during a held voice

- **WHEN** the composer disables the assignment, waits for acknowledgement and undoes the edit
- **THEN** no attack begins for that assignment during confirmed retirement and only later attacks resume
- **AND** the original voice continues without starting again

#### Scenario: Simultaneous source edits

- **WHEN** there is an unconfirmed source draft, a separate assignment reuses the number or an old session completes
- **THEN** a structural operation cannot install draft text or transfer note ownership
- **AND** only an explicit Apply to Audio can replace the sounding source

#### Scenario: Refused or unconfirmed transition

- **WHEN** the engine is incompatible, a request is stale or a transition is refused
- **THEN** the project edit and history remain available, and Blue reports any change still waiting for Play
- **AND** unresolved delivery retires the uncertain pass

### Requirement: Edit Mixer routes on the shared launcher

On an eligible shared launcher the desktop SHALL admit the live Mixer with the sounding writer, reconcile changes through the existing history and audio queues and keep the shared epoch through transport joins and stops. Refused operations SHALL remain available for correction or replay.

#### Scenario: Use a new Subchannel

- **WHEN** the composer adds a Subchannel and Send while a Clip is held, then undoes the edit
- **THEN** the sounding levels follow the confirmed route and return to the dry level without restarting the Clip

#### Scenario: Share ownership

- **WHEN** another supported transport joins or exits the same ready graph
- **THEN** the routing baseline remains current and late work cannot publish to a successor session

#### Scenario: Unsupported graph

- **WHEN** the engine or authored startup cannot accept a live routing companion
- **THEN** the ordinary plan stays available without claiming a dynamic update

#### Scenario: A later fader must not install a deferred layout

- **WHEN** a structural change was deferred during launcher startup and a composer later edits a supported fader or mute
- **THEN** the control acts on the sounding layout without publishing the deferred change
- **AND** restoring the original layout makes later eligible edits available again

### Requirement: Display shared Subchannel meters

When a qualified metered shared launcher owns a new Subchannel the desktop SHALL display only samples for that confirmed owner. It SHALL clear retired readings and reject stale peak resets without a project edit.

#### Scenario: Restore a Subchannel on the same pass

- **WHEN** a sounding Subchannel disappears and is restored through Undo
- **THEN** the restored strip awaits fresh measurements and cannot inherit the removed strip's peaks
- **AND** the original source and Master meters continue reporting

### Requirement: Launch Clips from a routed Score

Blue SHALL let a qualified Score-first project use a shared routed graph when the same Mixer and controls can be served throughout Score and Clips playback. Unsupported plans SHALL retain ordinary playback before publication, with no repeated project execution or double performer.

#### Scenario: Join a Clip

- **WHEN** a qualifying Score starts and a Clip joins after a live Send edit
- **THEN** the Clip and the remaining Score use the confirmed graph, and returning to Score preserves the transport clock

#### Scenario: Unsafe admission

- **WHEN** shared routing cannot preserve the exact fallback, writer, permissions or source order
- **THEN** the original playback path stays available and no second performance begins after an uncertain result

#### Scenario: Preserve the original Score

- **WHEN** the launcher would change Score coordinates, substitute a different Score duration into Global Score or exceed a negotiated limit during local encoding
- **THEN** playback uses the ordinary prepared Score and its Mixer, with an explanation
- **AND** an uncertain response after publication cannot launch another performance

### Requirement: Preserve shared input voices through dynamic Mixer gestures

Blue SHALL retain managed input and the identity of each qualified shared voice through Mixer routing and Undo. At a confirmed change each source SHALL use its intended route with no duplicate trigger or lost release.

#### Scenario: Independent voices

- **WHEN** a supported managed input note sounds during a live Mixer route change and a second source is triggered
- **THEN** the captured tones follow the route independently and releasing one does not stop the other

#### Scenario: Replay

- **WHEN** the session stops and restarts
- **THEN** the new session uses the project state and rejects callbacks or pending releases for the retired session

### Requirement: Follow new Send automation during playback

The desktop SHALL reconcile assignment, curve edits and release for an eligible confirmed Send added to a running ordinary Score. It SHALL preserve the sounding owner through refusal and use the current transport position without starting a new performance.

#### Scenario: Activate and release

- **WHEN** the composer assigns, edits, undoes and releases the Send lane during a held note
- **THEN** the contribution follows the acknowledged owner at the current beat and manual input resumes after confirmed release

#### Scenario: Reject stale work

- **WHEN** the owner changes, a preview is superseded, the pass ends or a late operation refers to an old target
- **THEN** the change cannot write to the new binding or defeat another owner's automation

#### Scenario: Change several controls before the next acknowledgment

- **WHEN** a gate, assignment, refused sibling edit, Undo and release arrive before the worker has finished the first delivery
- **THEN** matching edits retain their order and the released Send cannot remain under the old curve
- **AND** a rejected initial assignment cannot grant an unrelated queued point edit a new writer

#### Scenario: Undo a refused manual handoff

- **WHEN** the curve is deleted and the engine refuses to resume the stored manual value
- **THEN** Undo can reinstate that curve before or after the refusal reaches the desktop
- **AND** a subsequent confirmed release restores ordinary control

### Requirement: Reconcile Subchannel level and Balance while listening

The desktop SHALL follow a confirmed new Subchannel level and Balance during an eligible ordinary Score. Each parameter SHALL own its own assignment, curve, manual lock and release across history and gate changes.

#### Scenario: Apply curves without restarting

- **WHEN** a composer edits level and Balance on a new Subchannel during a held stereo note, then undoes and redoes a point edit
- **THEN** both channels follow their expected gain at the current playhead in the same pass

#### Scenario: Restore only a confirmed control

- **WHEN** an assignment, release, gate or preview races another operation
- **THEN** a newer or reused owner never receives stale values, and the manual writer returns only after release is confirmed
- **AND** a gesture affecting several controls is delivered together or deferred without partial changes

### Requirement: Edit parallel Mixer routes around confirmed Score curves

During an ordinary Score the workbench SHALL allow compatible parallel Mixer routing edits around confirmed dynamic automation without restarting playback. Pending, failed, moved or jointly edited curves SHALL NOT acquire a writer through a routing update.

#### Scenario: Edit around a sounding lane

- **WHEN** a user adds an independent path, adjusts its level, undoes and redoes the edit, then changes and releases an existing curve
- **THEN** one playback run retains the curve until release and audibly follows each acknowledged change

#### Scenario: Unconfirmed or changed site

- **WHEN** an edit requires an unconfirmed curve or changes an automated attachment
- **THEN** the authored edit remains undoable and the previous healthy audio continues with a visible deferral

### Requirement: Hear shared Mixer automation during Clip playback

An admitted shared playback session SHALL apply eligible new Mixer lane edits on the Score transport and restore manual control only after a confirmed handback. A stale or unsupported change SHALL preserve prior audio with a notice.

#### Scenario: Assign during a Clip

- **WHEN** a new route control is automated, edited, undone and released during shared playback
- **THEN** the original audio session stays active, the curve follows the Score clock and the prior Clip continues

#### Scenario: Changed run or refused edit

- **WHEN** a newer playback owner takes over or a lane cannot be confirmed
- **THEN** a previous receipt cannot redirect the current control or publish a deferred level

### Requirement: Change a parallel route under shared automation

The workbench SHALL preserve already confirmed independent shared automation when changing an eligible parallel path. It SHALL retain the running Clip and the Score transport clock without retriggering.

#### Scenario: Edit and undo during a Clip

- **WHEN** a separate Send is added, edited, undone or redone under an active shared curve
- **THEN** the Clip continues through the intended paths and the assigned control remains under the same automation until handback

#### Scenario: Unconfirmed ownership

- **WHEN** the proposal would use stale, pending, moved or unconfirmed control state
- **THEN** it cannot publish that state and the existing sound remains authoritative

### Requirement: Continue editing a saved Send in shared playback

The desktop SHALL recognize a qualified saved manual path after opening a project, keep the earlier routes audible during eligible parallel edits and refuse stale or unsupported graph substitution.

#### Scenario: Edit a reopened mix

- **WHEN** a held source uses a saved Send and the user adds, adjusts or undoes a parallel path
- **THEN** the captured audio follows the stored and changed paths independently without restarting the source

#### Scenario: Delayed startup

- **WHEN** the graph changes before confirmation
- **THEN** an unconfirmed topology remains deferred until a compatible restoration or a fresh playback session

### Requirement: Use the Send editor on a playing saved mix

A supported saved Send SHALL remain independently editable through the desktop controls while shared playback is active. A cancelled gesture SHALL restore the saved amount without a history edit.

#### Scenario: Preview and cancel

- **WHEN** the user starts a supported Send edit during playback and presses Escape
- **THEN** the signal returns to the earlier contribution and the stored amount remains unchanged

#### Scenario: Commit and Undo

- **WHEN** the user commits one gesture, undoes it and redoes it
- **THEN** the stored and audible values follow each action once, with no additional playback owner

### Requirement: Keep the two saved Send amounts independent

Shared desktop playback SHALL reconcile both admitted manual Sends through the existing ordered handover, including changes to the second amount alone.

#### Scenario: Pending or active edit

- **WHEN** the user changes just the Post amount before startup completes or edits a Send on the admitted pair
- **THEN** the other Send retains its contribution, cancellation restores the earlier amount and history can revisit a committed change without restarting the sounding source

#### Scenario: Incompatible proposal

- **WHEN** a different saved layout is proposed before the original graph is confirmed
- **THEN** the desktop keeps the earlier graph and defers the proposed layout without applying a later amount to the wrong Send

### Requirement: Duplicate a Send during shared automation

During supported shared playback the Mixer SHALL allow a confirmed Send with an active curve to be duplicated as a separate manual Send with the stored amount. Adjusting the copy SHALL leave the original assignment and playback intact.

#### Scenario: Edit the manual copy

- **WHEN** an automated Send is duplicated and the new amount is changed, undone and redone
- **THEN** only the copy changes its manual amount and the original keeps sounding according to its own curve without restarting the voice

#### Scenario: Change the original curve

- **WHEN** the original's automation value changes while the copy remains manual
- **THEN** both contributions remain independently audible and the copy keeps its own parameter identity and manual setting

### Requirement: Launch shared Clips with a saved automated Send

A supported Clips-first shared launch with a single assigned source Send SHALL install the saved curve at its original routing target before launching a voice. Its amount SHALL follow project beats independent of elapsed engine time.

#### Scenario: Reopen and launch

- **WHEN** a composer reopens a supported project, starts a Clip and joins the Score
- **THEN** the first audible block and following breakpoints use the saved curve, the join preserves the clock and the original curve retains exclusive control until released

#### Scenario: Fail closed or replay

- **WHEN** the required owner, capability or confirmed installation is unavailable
- **THEN** the automated launch cannot proceed as a manual mix, late work cannot restore it, and a new launch requires a fresh confirmation

### Requirement: Live controls on a compiled Subchannel delay

During supported Clips-first playback the desktop SHALL preserve the held source and compiled Mixer when adjusting a saved manual Post Send into a fixed stereo Subchannel Pre delay or bypassing that processor.

#### Scenario: Preview and change an amount

- **WHEN** a composer previews a new Send level and cancels, then commits a change and undoes it
- **THEN** the output follows the preview and returns to the stored amount on cancellation, and the durable change and Undo affect the same Send

#### Scenario: Join and bypass

- **WHEN** Score joins the running session and the composer bypasses and restores that effect
- **THEN** the held source remains in the same session, its contribution follows the compiled bypass and the restored signal includes the delay
- **AND** the desktop does not claim unrelated structural Mixer changes have been applied

### Requirement: Reassign a saved Send feeding a delay during shared playback

During eligible shared playback the desktop SHALL route a manual Send away from and back to its saved stereo Subchannel delay without restarting the held source.

#### Scenario: Edit and undo

- **WHEN** a composer sends the held source to Master instead of the saved delay and undoes that change
- **THEN** the same session follows both edits, and level and bypass still reach their correct owners

#### Scenario: Reject an unsupported route

- **WHEN** an edit cannot be applied to the active layout
- **THEN** the edit stays available for future playback and the desktop does not report it as sounding

### Requirement: Parallel Sends beside a saved Subchannel delay

During a supported shared run the Mixer SHALL admit an additional manual path from a source to a new Subchannel without replacing an existing Send or its retained stereo delay.

#### Scenario: Apply a parallel Send

- **WHEN** a composer adds an empty Subchannel, adds a source Send and adjusts its amount
- **THEN** both manual controls keep independent levels and the original delay continues on its own channel

#### Scenario: Remove or restore a path

- **WHEN** a new path is removed or restored through history, or a protected owner cannot be changed live
- **THEN** the documented controls reflect confirmed owners only and the held source remains usable through rejection and recovery

### Requirement: Move a retained Subchannel delay during shared playback

The Mixer SHALL preserve the retained saved delay and its history when the enabled processor moves between its original Subchannel Pre and Master Post within an admitted shared session.

#### Scenario: Move and restore

- **WHEN** a composer moves the original delay to Master Post and then undoes the move
- **THEN** there is one processor, the delay state survives both boundaries, and the held source and saved Send keep their identities

#### Scenario: Refuse a different owner

- **WHEN** a requested move uses another effect or an unsupported combination
- **THEN** the previously confirmed mix remains recoverable without granting its owner to a different entry

### Requirement: Removing and restoring a saved Subchannel delay

The desktop SHALL support removing the original enabled stereo delay from its admitted shared Subchannel Pre path, without restarting a held Clip, and restoring the same authored effect with fresh audio state on Undo after retirement.

#### Scenario: Remove and undo during playback

- **WHEN** the removal is acknowledged and the composer undoes the edit
- **THEN** the source, Send and Subchannel retain their identities, the original processor retires, and the restored processor first emits samples from its new lifetime

#### Scenario: Reject a different processor

- **WHEN** a replacement, stale proposal or conflicting change cannot prove ownership
- **THEN** the engine does not transfer the saved processor’s state to the new entry and an unrelated edit cannot publish an earlier refused change

### Requirement: Recover a saved delay edit after rack refusal

A failed saved delay installation due to native processor capacity SHALL preserve the last confirmed mix without automatic retry, and preserve the authored edit for Undo or a later Play.

#### Scenario: Refused request

- **WHEN** a controlled capacity failure prevents installing a restored processor
- **THEN** the acknowledged mix remains in control and an unrelated edit cannot install the refused effect

#### Scenario: Explicit retry

- **WHEN** the composer returns to the confirmed state then explicitly retries with capacity available
- **THEN** the new processor is confirmed once with the right project identity and controls

### Requirement: Move an independently restored Subchannel delay

The shared Mixer SHALL keep the active restored delay and its queued samples on a confirmed move between the original Subchannel Pre and Master Post sites.

#### Scenario: Move after restoring

- **WHEN** the user moves the restored active delay to Master Post and undoes the move
- **THEN** the restored instance and queued audio remain intact on the held source and Master runs last

#### Scenario: Conflicting edit

- **WHEN** a proposal changes another unconfirmed dependency or tries to use the retired token
- **THEN** the confirmed audio remains unchanged and cannot be transferred to a replacement

### Requirement: Remove and restore a sounding Subchannel

The shared Mixer SHALL atomically remove an eligible saved Subchannel, its processor and outgoing path while retaining its incoming Send and changing that Send’s destination to Master.

#### Scenario: Delete and restore

- **WHEN** the user removes the single eligible Subchannel during a held Clip and undoes the edit
- **THEN** the incoming Send stays at its tap and amount, Master remains last, and Undo restores the exact authored keys, order and routes with fresh runtime owners

#### Scenario: Unsafe removal

- **WHEN** the graph has a protected writer or a retired control targets the restored channel
- **THEN** no such operation may partially modify the active routing or target a new owner

#### Scenario: Meters after Undo

- **WHEN** a saved Subchannel is removed and restored while playback continues
- **THEN** the retired meter and peak clear cannot affect its successor, surviving channels retain their readings, and the restored meter uses fresh samples at the same full-scale reference

### Requirement: Paste a sounding effect into an occupied Score chain

During eligible ordinary Score playback the Mixer SHALL paste an independent copy of a qualified unbound effect immediately after the selected entry in an occupied Pre or Post chain. Each accepted change SHALL reach audio in one complete revision while retaining unaffected processing state and Master-last execution.

#### Scenario: Insert between a saved trim and a Send

- **WHEN** the composer copies a sounding Master delay and pastes after the saved trim preceding a manual Send
- **THEN** Copy leaves history and audio unchanged and Paste selects a fresh delay between the trim and the Send
- **AND** the copy starts with empty memory while the original continues processing the sum

#### Scenario: Reorder and travel through history

- **WHEN** the composer moves the copy ahead of the trim and then past the Send and uses Undo and Redo after each change has settled
- **THEN** the confirmed stereo output follows the authored order and moves preserve the running copy without retriggering the Score
- **AND** undoing Paste restores the saved chain and redoing Paste restores its authored copy identity with fresh processing state

#### Scenario: Reject an obsolete insertion point

- **WHEN** a selected paste anchor becomes stale before submission
- **THEN** the Mixer neither appends nor retargets the copy and the rejected request produces no history or audio revision

### Requirement: Create and transfer effects in an occupied Score chain

During eligible ordinary Score playback the Mixer SHALL preserve the distinct insertion points for New, row drop and Duplicate on occupied Pre and Post chains. Each accepted change SHALL have one history action and one complete audio adoption while unaffected processors retain state.

#### Scenario: Cancel or confirm New on a populated chain

- **WHEN** the composer starts a new effect from a trim preceding a Send and cancels after editing
- **THEN** no project revision, history entry or audio change occurs
- **AND** confirming a qualified delay in a new draft appends it after the Send even when the trim is selected

#### Scenario: Drop on a row and duplicate

- **WHEN** the composer drops a qualified library delay at the midpoint or on the lower half of the trim while the Send is selected and duplicates the dropped effect
- **THEN** the first delay follows the trim and the independent duplicate follows it before the Send
- **AND** each starts with fresh memory while earlier effects and the downstream Master continue processing

#### Scenario: Cut and revisit the chain

- **WHEN** the composer cuts the duplicate and uses Undo and Redo after each change settles
- **THEN** Cut captures the effect and removes only the duplicate, Undo restores authored identities, and restored processors start with fresh memory
- **AND** the original saved chain is clean on return and the edited order survives save and reopen

### Requirement: Prepare and resume a delay on an initially silent Subchannel

During eligible ordinary Score playback the Mixer SHALL let the composer duplicate an initially bypassed stereo delay on an unfed Subchannel and activate the copy before adding a manual source Send. The Mixer SHALL retain that processor and its feedback through subsequent bypass and resumption.

#### Scenario: Prepare a disabled copy

- **WHEN** a composer duplicates the disabled delay and enables only the new copy
- **THEN** the duplicate has independent identity and its initial disabled placement leaves audio unchanged with only the source trim installed
- **AND** activation preserves the direct signal while the original remains disabled and the Subchannel receives no input

#### Scenario: Admit the first Send

- **WHEN** the composer adds the first Pre or Post Send after the source trim
- **THEN** the selected tap feeds the Subchannel from its adoption block with the expected Send ramp and fader gains
- **AND** the delay processes the first arriving sample and contributes its echo 40 ms later without restarting the Score

#### Scenario: Bypass and resume the sounding copy

- **WHEN** the composer bypasses and re-enables the copy after at least three echo taps, allowing each transition to settle
- **THEN** the installed copy keeps its key while its wet output fades out and its processing pauses after the final fade block
- **AND** enabling it fades in the retained feedback, preserving the direct path, Send and same Score run through the final release tail

#### Scenario: Revisit the prepared chain after playback

- **WHEN** the composer uses Undo back to the saved state, Redo, Save and reopen
- **THEN** history restores the original and duplicate identities in the open document, returning to the savepoint clears dirty state and reopening preserves the disabled original before the enabled copy, the manual Send destination and the generated disk content

### Requirement: Address Library effect drops by Mixer row boundary

The Mixer SHALL accept a Library effect before or after each entry, including the first, and append over empty chain space. The indicated boundary SHALL determine one independent typed paste regardless of selection. A focused chain SHALL provide keyboard access to before-placement and retain ordinary Paste behavior.

#### Scenario: Drop before the first row

- **WHEN** another entry is selected and a Library effect is dropped on the first row's upper target
- **THEN** a fresh copy takes the first position, receives selection and keyboard focus, and Undo and Redo restore order and identities

#### Scenario: Drop after the last row

- **WHEN** a Library effect is dropped on the last row's lower target
- **THEN** exactly one copy follows that row and prior entries retain their order

#### Scenario: Invalid or competing target

- **WHEN** an addressed transfer has a stale source, row, document, revision or frame
- **THEN** publication fails without appending or consuming redo and an internal processor drag never becomes a paste

#### Scenario: Paste from the row menu

- **WHEN** a composer invokes Paste Library Effect Before from an effect or Send row
- **THEN** the named command shows the platform shortcut and pastes the captured Library effect before that entry only while the same clipboard and selection remain current
- **AND** a changed clipboard leaves the chain and any redo branch intact

### Requirement: Keep live Mixer edits visible during deferral

The workbench SHALL expose a current pending or partial live Mixer update in Mixer without switching to Output and SHALL preserve access to the detailed log.

#### Scenario: Continue editing a pending chain

- **WHEN** a live Mixer edit is deferred or only part of a chain has been applied
- **THEN** the composer can operate the next row in the same Mixer without reopening the panel
- **AND** the current warning is visible above the strips

#### Scenario: Retire pending status

- **WHEN** the pending change is fully resolved or its playback session ends
- **THEN** the pending notice clears and an older session cannot restore it
- **AND** unrelated engine errors keep their existing presentation

### Requirement: Hear an installed manual gain while dragging

During eligible ordinary Score playback the desktop SHALL preview an installed manual Master Post gain only while its exact binding, enabled owner and current authored baseline are confirmed. Gesture cancellation SHALL restore the confirmed sound without an edit. A successful release SHALL produce one undoable edit.

#### Scenario: Preview and cancel

- **WHEN** the composer drags the confirmed knob and presses Escape
- **THEN** the preview changes the running sound and cancellation restores the previous value without changing history

#### Scenario: Release and undo

- **WHEN** the composer releases the knob at a new value and then undoes the resulting edit
- **THEN** playback follows the released value and the previous committed value without restarting

#### Scenario: Protect the current owner

- **WHEN** the owner, run or control is stale or the engine lacks ordered preview delivery
- **THEN** no preview is redirected to an unconfirmed processor
- **AND** a failed restoration or uncertain write cannot leave the pass playing an unacknowledged override

### Requirement: Hand a moved gain to a running multipoint curve

During eligible ordinary Score playback a moved startup gain SHALL retain its compiled writer. A confirmed multipoint automation edit SHALL use the project clock, exclude competing manual writes and allow an acknowledged return to manual control.

#### Scenario: Continue a held tone through a curve edit

- **WHEN** a composer moves the gain and applies a multipoint curve after playback begins
- **THEN** both output channels follow the curve at the current project beat and the held source continues
- **AND** an earlier manual gesture cannot overwrite the curve

#### Scenario: Undo the automation change

- **WHEN** Undo removes the curve and the manual value is confirmed
- **THEN** only a current manual gesture may adjust that gain
- **AND** project history can restore the original placement and saved state

### Requirement: Deliver a qualified pasted gain at the current Score time

During ordinary Score playback the desktop SHALL use the original paste and its most recent qualifying history transition to deliver an eligible single automated gain on an unchanged empty-start processor graph. It SHALL keep automated and manual control authority separate and require confirmed adoption before treating the new owner as sounding.

#### Scenario: Paste and revisit the same gain

- **WHEN** the composer pastes a qualified enabled gain with a linear automation curve in Master Post during ordinary Score playback
- **THEN** the gain follows elapsed Score time on the same playback pass
- **AND** Undo restores the dry signal and Redo restores the gain at the later playback time

#### Scenario: Another publication cannot stand in for the gesture

- **WHEN** a stale, unrelated or incompatible edit would introduce an unconfirmed automated gain
- **THEN** the desktop keeps the new owner out of the sounding graph and grants it no manual writer
- **AND** an uncertain delivery follows the existing session retirement policy

#### Scenario: Undo restores a confirmed owner after an incompatible edit

- **WHEN** the composer restores the same gain after a deferred change, including with an independently muted strip
- **THEN** the desktop checks the actual running owner before allowing a switch to reopen
- **AND** the restoration cannot recreate a failed insertion or borrow another paste’s authority

### Requirement: Deliver point edits for the sounding inserted Score gain

For an ordinary Score pass with a confirmed inserted automated gain the desktop SHALL deliver qualified point edits and their Undo and Redo to the same acknowledged writer. It SHALL preserve the original playback clock and SHALL NOT recompile the processor or give a manual preview access to the automated control.

#### Scenario: Edit the sounding curve

- **WHEN** the composer assigns the same enabled control to a Score row then edits its eligible curve
- **THEN** assignment alone does not replace the writer and the point edit updates it on the existing clock
- **AND** Undo and Redo revisit the respective curves at the current playback time

#### Scenario: The writer is unavailable

- **WHEN** a paste is unconfirmed or a curve edit is refused or stale
- **THEN** the desktop preserves the project edit without authorizing a different writer or retrying on an unrelated edit
- **AND** it stops using a session whose ownership is uncertain

### Requirement: Follow automation removal and history on a confirmed inserted Score gain

The desktop SHALL reconcile removal of one eligible inserted gain assignment and its Undo and Redo with the acknowledged private control during ordinary Score playback. It SHALL exclude this pair from general manual preview and write operations. A dedicated private amount operation requires a confirmed release.

#### Scenario: Remove and restore the active line

- **WHEN** the composer removes the assigned line and invokes Undo then Redo during playback
- **THEN** the same confirmed processor follows the authored fixed amount, the elapsed curve and the fixed amount again
- **AND** the project retains each history operation independently of the audio result

#### Scenario: Another change arrives before acknowledgement

- **WHEN** a request is superseded, refused or delayed
- **THEN** only the latest eligible intent can follow the actual acknowledged owner
- **AND** no unrelated edit retries a refusal or borrows a stale or uncertain writer

### Requirement: Follow committed knob changes on a released inserted Score gain

The desktop SHALL deliver a proven fixed amount edit and its Undo and Redo to the same confirmed private processor after automation removal during ordinary Score playback.

#### Scenario: Change the released amount and restore automation

- **WHEN** the composer changes the released gain, uses Undo and Redo and reassigns its line
- **THEN** the same gain follows the committed amounts and resumes its line at elapsed playback time
- **AND** no general manual writer is authorized by the fixed value

#### Scenario: The release is unresolved

- **WHEN** a change competes with release, reassignment or a refused or uncertain delivery
- **THEN** only changes proven against the current acknowledgement may reach audio
- **AND** an unsupported change remains a project edit without replaying a rejected mode transition

### Requirement: Hear a provisional drag on the released Score gain

The desktop SHALL keep provisional values of a released inserted Score gain separate from its committed amount and automation, with authority limited to the confirmed processor and current playback pass.

#### Scenario: Commit or cancel the current drag

- **WHEN** a composer previews several values on the same released gain
- **THEN** committing the last value does not briefly restore the old amount
- **AND** cancelling restores the confirmed sound without a history edit

#### Scenario: A control becomes stale

- **WHEN** a preview is refused or loses its owner during a transition
- **THEN** only the active gesture may request further delivery
- **AND** stale values cannot reach a restored line or replacement processor

### Requirement: Paste an automated Master gain during qualified shared playback

The desktop SHALL deliver an eligible automated Master Post gain on its matching shared launcher only for an explicit paste or eligible redo and SHALL preserve the prior confirmed mix on refusal.

#### Scenario: Paste while a shared voice is sounding

- **WHEN** the composer pastes a compatible gain into the otherwise unchanged shared routing graph
- **THEN** the confirmed gain follows the project beat on the same performer
- **AND** Undo retires it and an eligible Redo follows the current project beat

#### Scenario: A different session or edit intervenes

- **WHEN** a stale or incompatible edit or completion reaches the desktop
- **THEN** the desktop cannot borrow the shared writer for ordinary playback, manual control or another project
- **AND** an unrelated edit cannot replay a refused paste

#### Scenario: Restore the confirmed gain after an unsupported edit

- **WHEN** the composer undoes a deferred bypass or topology edit back to the installed gain
- **THEN** the exact current receipt can clear the refusal without publishing another writer
- **AND** Undo of the paste can still retire the original gain

#### Scenario: Mute and reopen during a paste

- **WHEN** a switch is queued behind an automated shared paste
- **THEN** the confirmed gain can be muted and reopened without replacing its writer
- **AND** a refused paste permits a safe closure but cannot authorize reopening or retry

#### Scenario: A different pass replaces the original before acknowledgement

- **WHEN** a request or reply belongs to a retired routing layout
- **THEN** it neither publishes a new gain nor changes the replacement session's recorded rack, switches or graph

### Requirement: Preserve ordered Mixer eligibility with an unused Subchannel

The desktop SHALL try the ordered Mixer when an otherwise qualified empty ordinary Score layout contains a single unused Subchannel and all non-Master outputs feed Master directly.

#### Scenario: Paste with an empty parallel strip

- **WHEN** the user plays the qualified project and pastes a supported private filter on Master Post
- **THEN** only the confirmed placement affects the mix and Undo restores the dry output while retaining the Subchannel
- **AND** the existing admission checks and fallback remain in force

### Requirement: Deliver an authorized sample insertion on an ordinary Score

The desktop SHALL prepare the supported Master Pre sample insertion only for the current nonlooping ordinary Score and under that project's explicit audio grant, outside the UI thread.

#### Scenario: Install a recording in a running Score

- **WHEN** an eligible edit requests an authorized mono recording on an empty rack
- **THEN** the same running performance adopts the current recording and retains project history
- **AND** the reader uses private audio independently of later changes to the original

#### Scenario: Refuse unavailable or outdated recordings

- **WHEN** the recording is missing, inaccessible, or superseded before publication
- **THEN** the old mix continues without adopting the stale request
- **AND** a correction can follow an explicit return to the dry rack without implicit folder authorization

### Requirement: Admit a stereo gain on an ordinary mono Track

The desktop SHALL offer the pan-switching companion for eligible ordinary playback with a verified mono Track and preserve the existing writer fallback.

#### Scenario: Commit a stereo gain during a running ordinary Score

- **WHEN** a composer inserts the eligible stereo gain on a verified mono Track
- **THEN** the desktop delivers the new rack through the current Score session and reconciles Undo and Redo
- **AND** the project remains editable if publication is refused

#### Scenario: Preserve existing routing and playback choices

- **WHEN** a scheduled writer is selected or the ordinary companion is ineligible
- **THEN** existing playback and permissions remain in force
- **AND** a dry panned Mixer retains the previously supported routing gestures

### Requirement: Deliver desktop four-channel Score routing

The desktop SHALL retain the four compiled outputs when negotiating the supported dry ordinary routing companion.

#### Scenario: Edit and reverse a route during playback

- **WHEN** a running eligible four-channel Score changes its main output route through an existing Subchannel
- **THEN** the desktop delivers the route, Undo and Redo on the same pass with the compiled meter layout

#### Scenario: Fall back without a stereo substitution

- **WHEN** the host declines this optional companion or a later processor cannot be admitted
- **THEN** the desktop preserves the four-channel ordinary startup or the previous confirmed mix respectively
- **AND** project editing remains available

#### Scenario: Preserve a queued mute before a gain increase

- **WHEN** a mute is requested before a gain increase during routed startup or playback
- **THEN** combining queued requests preserves the switch before that increase
- **AND** if the switch is refused, the increase waits for a confirmed switch or correction

### Requirement: Apply matching four-channel Master Post gains

The desktop SHALL deliver eligible Master Post gains from the existing effect editor to a compatible ordinary four-channel performance.

#### Scenario: Complete and reverse an insertion

- **WHEN** a composer inserts a supported four-channel Master Post gain, undoes and redoes the edit
- **THEN** all four signals follow the committed values on the same pass
- **AND** a failed width check leaves the last confirmed audio intact and the project editable

#### Scenario: Correct a refused projection in place

- **WHEN** an incompatible fixed rack edit is refused before publication
- **THEN** Mixer remains visible with the correction and the next command available
- **AND** a late failure cannot overwrite a more recent deferred edit

### Requirement: Edit saved four-channel Master Post gains during playback

The desktop SHALL deliver eligible Master Post gains on the first pass after reopening a compatible ordinary four-channel project.

#### Scenario: Reopen, bypass and extend a saved rack

- **WHEN** a composer starts an eligible saved rack, bypasses one processor, undoes, inserts another compatible gain and undoes again
- **THEN** all four signals follow the committed values on the same pass
- **AND** the two original processors retain their identities and independent settings

### Requirement: Keep scheduled Track audio during deferred processor changes

A scheduled Track that cannot switch processor and panning together SHALL keep its confirmed audio through an unsupported insertion and allow the composer to reverse it or replay the edited project.

#### Scenario: Paste a stereo gain on a scheduled mono Track

- **WHEN** the composer pastes a stereo processor on a scheduled mono Track without a live handoff
- **THEN** the desktop identifies the pending change while the old mono image continues
- **AND** Undo restores the previous project state and replay with the effect uses the processed stereo image

### Requirement: Reach Mixer chains in a constrained view

The desktop SHALL keep chain rows and empty-chain commands reachable without requiring Mixer maximization or changing the saved dock size.

#### Scenario: Navigate a scrolled strip

- **WHEN** the composer navigates to a chain or entry outside the current Mixer viewport
- **THEN** the active target is revealed within the available bounds and actions address that target
- **AND** scrolling the source region does not displace Master horizontally

#### Scenario: Preserve the focused editor

- **WHEN** an editor has text focus or a chain changes while an action is pending
- **THEN** navigation respects the editor and stale actions cannot select or change a different processor

### Requirement: Preserve the intended Send through chain commands

Mixer keyboard and menu actions SHALL address the selected Send and chain without diverting text-editor shortcuts.

#### Scenario: Add and move a Send

- **WHEN** the composer adds a Send to a chain or chooses an explicit position for a move
- **THEN** Add appends and Move uses the chosen gap while retaining the moved owner
- **AND** a cancelled choice changes neither the project nor history

#### Scenario: Copy or reverse a Send command

- **WHEN** a supported command copies, bypasses or removes a Send
- **THEN** a copy has an independent identity and Undo restores the affected state and original references

### Requirement: Retire interrupted Send moves without publication

The desktop SHALL cancel or refuse a Send move when the gesture is abandoned or its project target is stale.

#### Scenario: Cancel a Send drag

- **WHEN** the composer cancels dragging a Send and then releases the pointer over a legal destination
- **THEN** no move is committed and the original selection and clipboard remain usable

#### Scenario: Revalidate the intended move

- **WHEN** a competing edit changes the source, the destination or the draft that would be displaced
- **THEN** the rejected drop preserves the intervening work and creates no history entry

#### Scenario: Keep chain commands separate from the pointer move

- **WHEN** a Mixer row is being dragged and the focused chain receives a competing keyboard command
- **THEN** the command cannot change that move, the selected entry or the clipboard
- **AND** losing the left button before or after the drag threshold cannot publish a later drop
- **AND** ordinary commands resume once the move ends and unrelated file drags do not suppress Mixer Copy

### Requirement: Respect the running fader when moving a Send

The desktop SHALL preserve the identity of a supported Send while changing which side of the fader it samples during playback.

#### Scenario: Move across a non-unity fader and reverse the edit

- **WHEN** the composer moves a running Send from Pre to Post and uses Undo and Redo
- **THEN** the same playback pass follows the selected tap in both channels through each edit
- **AND** the move and its reversal preserve the Send and unrelated Mixer state

### Requirement: Keep sounding Subchannel writers separate from saved edits

The desktop SHALL distinguish a Subchannel still referenced by authored code from one required only by running code.

#### Scenario: A project contains a named writer

- **WHEN** a composer attempts to remove a Subchannel referenced by a known authored output or compiled bus alias
- **THEN** the action is refused without changing history or routing

#### Scenario: Correct and save while the old writer still sounds

- **WHEN** the composer removes the reference in source, removes the destination and saves a copy while the prior writer is still installed
- **THEN** the saved copy reflects the corrected project and the running writer keeps its destination
- **AND** a new performance of the reopened copy uses the corrected routing

### Requirement: Apply an eligible instrument while Clips are sounding

The desktop SHALL route explicit Apply to Audio to the same admitted Clip performance and keep its sounding source distinct from the current project draft.

#### Scenario: Edit without interrupting the performance

- **WHEN** a composer changes a qualified instrument source while its Clip is playing
- **THEN** the editor reports a pending source change without applying it automatically
- **AND** an explicit successful Apply updates later attacks while the current note continues

#### Scenario: A source request fails or outlives its run

- **WHEN** compilation is refused or a stale completion arrives after a stop, replacement or restart
- **THEN** the edited source remains recoverable and a previous result cannot claim the new run

### Requirement: Apply individual instruments during Clip playback

The desktop SHALL let a user explicitly apply an eligible selected shared instrument independently of other edited instruments and the Mixer strip order.

#### Scenario: Independent edits

- **WHEN** two committed bodies differ from their sounding versions and one is applied
- **THEN** the selected target alone becomes current and the other continues to indicate a pending change

#### Scenario: History and replay

- **WHEN** a body is reverted, rejected or rolled back
- **THEN** its status and powered replay decision use the actual sounding source and preserve unrelated pending work

### Requirement: Reconcile shared assignment removal and restoration

During a qualified Clip performance the desktop SHALL reconcile a matching assignment withdrawal or restoration without applying unpublished source text or reassigning held voices.

#### Scenario: Retire or restore an assignment

- **WHEN** a qualified project operation disables or removes a shared assignment and Undo restores that owner
- **THEN** retirement prevents new attacks while retained notes finish, and confirmed restoration permits future attacks using the last confirmed body

#### Scenario: Reverse an outstanding change

- **WHEN** a pending change is superseded by history or a new performance
- **THEN** a late receipt cannot label another owner or performance as current and unrelated pending changes remain recoverable

### Requirement: Keep embedded Track audio aligned through Clip handoff

A supported embedded Track SHALL retain its own Mixer path during a shared Score and Clip handoff. A compatible routing change SHALL NOT wait for launch quantization.

#### Scenario: Wait for a bar

- **WHEN** a later Clip launch is reserved on a sounding Track and a supported route is applied
- **THEN** the new mix is heard before launch, the Clip takes over on its boundary, and an independent held Track remains continuous

#### Scenario: Return to Score

- **WHEN** the Track returns from a Clip after a route change
- **THEN** only the expected subsequent Score attacks join the existing performance and the correct routes survive Undo and Redo

#### Scenario: Transport lifecycle

- **WHEN** a qualified shared performance pauses, wraps or restarts
- **THEN** audio and receipts agree with the participating sources and a stopped run cannot control its successor

### Requirement: Keep shared performance gestures on the confirmed Mixer

Eligible shared performance gestures SHALL follow the current Mixer and release their own voices without retriggering or disabling other sources.

#### Scenario: Live and preview gestures

- **WHEN** a user triggers a supported live scene or holds a supported preview during shared playback and changes routing
- **THEN** the performance retains its identity and the requested signals follow the confirmed path

#### Scenario: Release and disconnect

- **WHEN** an input disconnects or a gesture ends while other sources are active
- **THEN** the owned voice retires and the remaining sources follow the correct Track, solo and Master gates

### Requirement: Coordinate shared routing and automation edits

Shared playback SHALL preserve each automation owner across a compatible routing change and prevent a stale result or manual preview from taking ownership.

#### Scenario: Point edit during adoption

- **WHEN** a point changes while a compatible independent route is pending
- **THEN** the latest eligible curve reaches the correct site after adoption and its duplicate starts manual

#### Scenario: Ownership change

- **WHEN** a user releases or removes an automated site and undoes the change
- **THEN** the graph either adopts a validated transition or preserves its confirmed state with an explicit wait and no partial retargeting

### Requirement: Keep shared panning through routing changes

Qualified shared panning SHALL apply to the correct signal in processing order without changing an unrelated path.

#### Scenario: Two taps

- **WHEN** a held voice is routed through a supported panner
- **THEN** Pre and Post signal levels follow the configured mode and tap order

#### Scenario: Reversal

- **WHEN** a supported Balance change is cancelled or undone
- **THEN** playback retains its owner and returns to the confirmed stereo mix

### Requirement: Distinguish meter readings from unavailable shared audio

Shared Mixer telemetry SHALL be attributable to the current run and SHALL NOT create document history or invent levels for missing samples.

#### Scenario: Route changes

- **WHEN** the monitored path changes while audio continues
- **THEN** eligible readings follow the new signal and clearing retained peaks leaves project content unchanged

#### Scenario: Disable and restart

- **WHEN** metering or playback stops and later resumes
- **THEN** stale readings cannot be mistaken for the new performance

### Requirement: Exercise sustained Mixer editing and recovery

A qualified Mixer performance SHALL retain the intended signal and source ownership through repeated edits and reversals and SHALL clean up after cancellation or failure.

#### Scenario: Repeated edits

- **WHEN** a supported route is changed and reversed repeatedly
- **THEN** the captured signal follows the confirmed edits and a reopened final project renders the intended result

#### Scenario: Recovery

- **WHEN** an edit fails or is cancelled before shutdown
- **THEN** the last safe state remains recoverable and a fresh run cannot inherit stale work

### Requirement: Native project identities and owned recovery replacement

The desktop SHALL recognize an explicitly opened recovery sibling through equivalent parent paths and preserve ownership checks when replacing an existing saved project or recovery snapshot with active handles.

#### Scenario: Explicit recovery through another parent spelling

- **WHEN** a project and its explicit recovery sibling are opened together through different names for the same directory
- **THEN** the project does not generate an additional automatic sibling prompt
- **AND** the explicit copy is still checked and reported independently

#### Scenario: Windows replacement with retained ownership

- **WHEN** the project or recovery owner publishes staged bytes to a verified existing target
- **THEN** it keeps the required ownership checks through replacement and only records success after publication
- **AND** a failed replacement does not delete the previous file or an identified foreign staging file

### Requirement: Project Audio lifetime and confirmed changes

The desktop SHALL offer Render on Play by default and Always On through the Project Audio context menu and the shared realtime settings, independently of file edits and explicit power holds.

#### Scenario: Change lifetime

- **WHEN** the user opens the power menu with a secondary click
- **THEN** mark the saved choice and keep the primary action independent
- **AND** a dismissed menu or failed save does not start audio or change the stored preference

#### Scenario: Stop and reactivate

- **WHEN** the next eligible shared Score or Clips performance with managed input starts with Always On selected
- **THEN** keep the project engine ready across transport Stop, release a preference hold at a safe idle boundary under Render on Play and preserve an explicit manual hold
- **AND** preserve the normal Stop and live editing behavior of independent Score-only performances
- **AND** opening or recovering a project alone does not start playback or grant script access

#### Scenario: Compare with acknowledged sound

- **WHEN** the preset carries saved edits or a draft matches the confirmed startup or applied source
- **THEN** the preset flag alone never displays Modified, and an unchanged source does not appear modified
- **AND** retain Update for preset edits and pending status for an outstanding application

### Requirement: Recognizable compact workbench controls

The desktop SHALL separate inactive dock tabs and expose control state without using an idle focus outline.

#### Scenario: Dock tabs at rest and on hover

- **WHEN** a user scans and hovers adjacent dock tabs
- **THEN** show single dividers between inactive neighbors, preserve the selected tab edge and fit the compact close mark without shifting the label or neighboring tabs

#### Scenario: Check chain and keyboard routing

- **WHEN** a visible group or layer header offers note processor editing
- **THEN** show a quiet N control for an empty chain matching the other layer actions and distinguish a populated chain with a visible mark
- **AND** expose Virtual Keyboard routing as a dropdown with Focused Target and Direct Channel, identifying the selected mode

### Requirement: Stable library search presentation

Libraries SHALL retain the previous view while searching and publish only current results.

#### Scenario: Type and clear

- **WHEN** the query changes rapidly
- **THEN** retain visible rows without permitting stale actions and delay busy feedback for slow searches without changing layout
- **AND** clearing restores browsing and superseded replies cannot replace it

### Requirement: Scroll overflowing workbench dock tabs

Horizontal dock groups in main and floating frames SHALL expose hidden tabs in each available direction without changing selection when scrolling.

#### Scenario: Discover and reveal a hidden tab

- **WHEN** tabs extend beyond the viewport
- **THEN** a subtle fade and clickable chevron appear on each obscured side and disappear at that limit without moving neighboring tabs or fixed controls
- **AND** clicking reveals the nearest obscured tab in that direction without activating it

#### Scenario: Browse with a wheel or trackpad

- **WHEN** the pointer is over the tabs and the composer scrolls vertically or horizontally
- **THEN** either axis moves the row horizontally, using the dominant axis once for a diagonal gesture and respecting continuous scroll deltas
- **AND** scrolling down reveals later tabs and scrolling up reveals earlier tabs without scrolling the panel beneath

#### Scenario: Bound changes to the actual tab row

- **WHEN** the user scrolls, resizes, zooms, closes or moves tabs
- **THEN** the range stops at the first and last tab with no reserved blank tail and vanishes when the tabs fit
- **AND** dragging to the end, hover close, panel menus, fullscreen and group moves remain available

#### Scenario: Reveal a new selection

- **WHEN** the active panel changes or a focused tab is navigated with Left, Right, Home or End
- **THEN** reveal the newly active or focused tab within the group without affecting another group or intercepting editor keys
- **AND** subsequent manual browsing remains in place until a new reveal is requested

#### Scenario: Reveal the current selection again

- **WHEN** app zoom changes or the user explicitly requests the already selected panel with the Window menu or its shortcut
- **THEN** the active label is brought into the visible tab strip at the new scale, showing its leading portion if it is wider than the available space
- **AND** an explicit command affects only the requested group and subsequent ordinary redraws preserve manual browsing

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

### Requirement: Two-way authored composition exchange

Blue SHALL check authored values after edits in both desktop applications.

#### Scenario: Return trip

- **WHEN** the originating application reopens the exchanged copy
- **THEN** the receiver edits survive alongside untouched references and media timing

#### Scenario: Savepoint

- **WHEN** a later edit is undone to the saved state
- **THEN** the project is clean and redo restores the edit

### Requirement: Retain active managed playback

The desktop SHALL apply Always On to an already playing or paused shared Score or Clips run with confirmed managed input before its next Stop.

#### Scenario: Select Always On during a shared run

- **WHEN** the saved preference changes to Always On during confirmed shared playback and the user stops
- **THEN** park the same run, retain managed input and allow replay
- **AND** switching back releases the preference hold at safe idle without replacing explicit Power ownership

#### Scenario: Exclude unconfirmed playback

- **WHEN** a run is preparing, lacks managed input, has fallen back to ordinary playback or has been replaced
- **THEN** changing the preference alone does not start, capture or restart it

#### Scenario: Stop an independent stock Score

- **WHEN** the composer stops an independent stock Score or the pass completes with Always On selected
- **THEN** retire the single-use stock performer without implicitly initializing another project orchestra
- **AND** allow the composer to request a new performance directly through Play, preserving independent live editing where available

### Requirement: Inspect listed SoundFonts by drag

Blue SHALL inspect listed SoundFonts by drag.

#### Scenario: Use the scoped workspace command

- **WHEN** the relevant editor or settings is active
- **THEN** apply the scoped behavior. When the composer drops a listed SF2 on SoundFont Viewer, resolve the same listed file and show its metadata without editing the project. The newest open SHALL win and a vanished entry SHALL produce a diagnostic.

### Requirement: External command permission prompt and settings

Blue SHALL ask before executing a project's `External` commands, display the shell-execution warning before project text, list the sanitized unique command lines, and remember an answer only for the same saved project file and unchanged command/text fingerprint.

#### Scenario: First use

- **WHEN** a user plays, renders, previews, or tests a project containing a non-empty `External` sound object or `Machine(EXTERNAL)` object
- **THEN** Blue shows the shell-execution warning before any project text, lists the sanitized command lines, and offers `Don't Allow`, `Allow Once`, and (for saved projects without unsaved External edits) `Always Allow`

#### Scenario: Changed command or text

- **WHEN** any `External` command line or input text body changes after `Always Allow`
- **THEN** Blue invalidates the remembered grant and asks again before running it

#### Scenario: Unattended or MCP request

- **WHEN** an unattended render or MCP call needs `External` permission that is not granted
- **THEN** it fails with `EXECUTION_REQUIRED` without opening a prompt

#### Scenario: Withdrawal and revocation

- **WHEN** the user withdraws External permission in Project Properties or removes it in Settings → Scripts
- **THEN** running and waiting External work is cancelled and future runs ask again

### Requirement: Clojure library prompt

Blue SHALL ask before it downloads a project's Clojure libraries and remember an answer only for the same project file and the same list.

#### Scenario: First use

- **WHEN** a user plays a project that lists Clojure libraries
- **THEN** Blue names the libraries, versions and repositories and offers Don't Allow, Allow Once and Always Allow for This Project

#### Scenario: Changed list

- **WHEN** a library or version changes after Always Allow
- **THEN** Blue asks again

#### Scenario: Unattended request

- **WHEN** a render or a remote request needs libraries that were not allowed
- **THEN** it fails with a message and no prompt opens

### Requirement: Project default score and UDO settings

Program Settings SHALL configure and persist the default layer group type, default layer height, default UDO style, primary and secondary ruler time bases, snap state and value, and SMPTE format for new projects and newly added UDOs.

#### Scenario: New project uses Track or SoundObject layer group and height

- **WHEN** a user selects Track Layer or SoundObject Layer and a default layer height in Project Defaults and creates a new project
- **THEN** the new project opens with that root layer group type and layer height, reloads with zero diagnostics, and has no orphaned mixer track groups

#### Scenario: New project uses ruler, snap, and SMPTE defaults

- **WHEN** a user configures primary ruler, secondary ruler enabled and time base, snap enabled and value, and SMPTE format (including drop-frame) and creates a new project
- **THEN** the new project opens with matching ruler formats, snap settings, and SMPTE rate/drop-frame behavior

#### Scenario: New UDO uses Default UDO Style

- **WHEN** a user changes Default UDO Style and adds a new UDO
- **THEN** the new UDO is created in the configured style

#### Scenario: Persistence, cancel, and reset

- **WHEN** a user cancels edits, applies edits and reloads, or resets Project Defaults
- **THEN** Cancel discards unsaved edits, Apply persists them across restart without disturbing other settings, and Reset restores Electron defaults and omits the default object from disk

### Requirement: Player and worker retirement counts

Blue SHALL account for retired work without relying on elapsed time.

#### Scenario: Late completion

- **WHEN** an obsolete run completes after replacement
- **THEN** the new owner is unchanged and every retired resource is accounted for

#### Scenario: Interrupted write

- **WHEN** a host window is lost with an uncertain write
- **THEN** shutdown preserves reconciliation and does not resubmit the operation

### Requirement: Opcode and widget key completion

Csound editors SHALL complete the opcodes of the installed Csound and the replacement keys of the widgets that belong to the edited instrument or effect. Completion SHALL NOT wait for Csound or the network.

#### Scenario: Opcode

- **WHEN** a user types the start of an opcode name and accepts a row
- **THEN** the opcode name replaces the typed text in one undoable step

#### Scenario: Csound cannot be asked

- **WHEN** no opcode list has been read from Csound
- **THEN** the bundled opcode names are offered

#### Scenario: Widget key

- **WHEN** a user types `<` in the code of an instrument or effect with widgets
- **THEN** the keys that code generation replaces for its own widgets are offered, and no other owner's keys

#### Scenario: Less-than sign

- **WHEN** `<` compares two values
- **THEN** no widget key is offered

### Requirement: Opcode help from the manual

Help for an opcode SHALL show its manual page from the configured manual address, or information generated from the installed Csound when the page cannot be read. Blue SHALL request a page only when the user asks for help on that opcode.

#### Scenario: Page available

- **WHEN** a user asks for help on an opcode with a known page
- **THEN** the page's text appears in the editor's help without scripts, images or embedded content

#### Scenario: Page unavailable

- **WHEN** the page is missing, too large, slow or cannot be reached
- **THEN** the generated information appears and typing continues without delay

#### Scenario: Typing

- **WHEN** a user types or moves through the completion list
- **THEN** no request is sent

#### Scenario: Requests turned off

- **WHEN** the user turns off reading help from the manual
- **THEN** help shows generated information and no request is sent

#### Scenario: Late page

- **WHEN** a page arrives after the text, focus or manual address changed
- **THEN** the editor shows nothing for it

### Requirement: Remember MIDI import grouping

Blue SHALL remember MIDI import grouping.

#### Scenario: Use the scoped workspace command

- **WHEN** the relevant editor or settings is active
- **THEN** apply the scoped behavior. When the composer sets and applies the MIDI import default, reopen the settings and preselect it on a new import. A per-import override SHALL remain local to that dialog.

### Requirement: Clip edits during playback

A clip edit, undo or redo SHALL be heard while clips play, without stopping them. A loop MUST change only at its repeat.

#### Scenario: Edit a looping clip

- **WHEN** a user edits the notes or length of a clip while it loops
- **THEN** the current repeat finishes as it was, the next one plays the edited version in time and other Tracks are unaffected

#### Scenario: Launch after an edit

- **WHEN** a clip was edited or added while others play and the user launches it
- **THEN** the current version of the clip starts

#### Scenario: One-shot

- **WHEN** a user edits a one-shot clip while it sounds
- **THEN** it finishes as it began and the next launch plays the edited version

#### Scenario: A clip that cannot be updated

- **WHEN** an edited clip cannot be prepared, needs a script or uses something that the running pass does not have
- **THEN** its last version keeps playing, other edited clips are updated and a notice names the clip

#### Scenario: Stop during an update

- **WHEN** the user stops, replaces the project or starts another session while an edit is being prepared
- **THEN** the late result changes nothing

#### Scenario: First repeat after an accepted pitch edit

- **WHEN** the active launcher accepts a new pitch before the first repeat of a block-aligned loop while a second Track and an edited one-shot are still sounding
- **THEN** the loop SHALL switch at the repeat frame on its original activation clock
- **AND** the other Track and the already sounding one-shot SHALL continue their previous waveforms across that frame

### Requirement: Competing saves and draft recovery

Blue SHALL protect recoverable edits and competing disk changes.

#### Scenario: Conflict

- **WHEN** the disk differs at final comparison
- **THEN** the competing bytes survive and local edits remain recoverable

#### Scenario: Quit veto

- **WHEN** a pending save fails or is cancelled
- **THEN** the affected project stays open with its draft or committed unsaved edit

### Requirement: Windows export destination identity

The desktop SHALL verify the selected output directory identity for render and CSD publication and the confirmed existing instrument file identity before replacement on Windows. It SHALL refuse publication when the identity changes or cannot be verified.

#### Scenario: Same path has a different directory

- **WHEN** another directory occupies the reserved output directory path at the final check
- **THEN** the export fails without publishing into the replacement

#### Scenario: Replacement matches the instrument stamp

- **WHEN** a different file of identical size and modification time replaces the confirmed instrument after worker verification and before the publication check
- **THEN** the export reports a conflict and preserves the competing file

#### Scenario: An open handle prevents instrument replacement

- **WHEN** a reader denies delete sharing during replacement
- **THEN** publication fails, the original survives and a newly confirmed export can succeed after the reader closes

### Requirement: Export staging ownership

The desktop SHALL check ownership before publishing or cleaning up a staged CSD or instrument export on every supported desktop.

#### Scenario: Another writer substitutes the staged file

- **WHEN** a different file occupies the temporary name before confirmation, cancellation or final publication
- **THEN** the desktop neither publishes nor removes that file and preserves any existing destination

#### Scenario: A moved parent has a replacement with the same temporary name

- **WHEN** the reserved CSD output folder is moved and a different folder contains a file at the original stage path
- **THEN** the desktop rejects publication and leaves the other writer's file intact

### Requirement: Opcode manual and insertion

The Csound editor context menu SHALL offer Open Manual for the opcode at the caret and insertion of opcodes by category. The opcodes SHALL come from the installed Csound when it can be asked, and otherwise from the bundled table. Opening the menu SHALL NOT wait for Csound.

#### Scenario: Known opcode

- **WHEN** the caret is on an opcode with a known manual page and the user chooses Open Manual
- **THEN** that page opens in the system browser at the configured manual address

#### Scenario: No opcode

- **WHEN** the caret is not on an opcode with a known manual page
- **THEN** Open Manual is disabled

#### Scenario: Insert an opcode

- **WHEN** a user chooses an opcode with text selected
- **THEN** its name and argument types replace the selection in one undoable step

#### Scenario: Opcode without a category

- **WHEN** the installed Csound reports an opcode that the bundled table does not contain
- **THEN** the opcode appears under Other

#### Scenario: Csound cannot be asked

- **WHEN** the engine is missing, too old or fails to list opcodes
- **THEN** the menu offers the bundled names and inserts the name alone

#### Scenario: Invalid manual address

- **WHEN** a user enters a manual address that is not an absolute `https:` or `file:` address, or that has credentials, a query or a fragment
- **THEN** the address is refused with a reason and the saved address is unchanged

### Requirement: Blue insertion menus in the Csound editor

The context menu of the Csound editors for Global Orchestra, Global Score, Tables, instrument code, UDO code, effect code and Blue Live code SHALL offer insertion of Blue variables and Blue opcodes.

#### Scenario: Insert a variable

- **WHEN** a user chooses a Blue variable with text selected
- **THEN** it replaces the selection in one undoable step

#### Scenario: Read-only editor

- **WHEN** the editor is read-only
- **THEN** no entry changes its text

### Requirement: Use Code Repository in Live Code

Blue SHALL use Code Repository in Live Code.

#### Scenario: Use the scoped workspace command

- **WHEN** the relevant editor or settings is active
- **THEN** apply the scoped behavior. When the composer invokes Code Repository from the editable Live Code buffer, offer capture of the selected text and scoped insertion. A stale or canceled insertion SHALL leave the draft unchanged.

### Requirement: Bound offscreen Score object work

For a measured horizontal viewport the desktop SHALL avoid constructing distant SoundObject controls on ordinary redraws while preserving complete placement geometry and the controls needed for interaction.

#### Scenario: Dense range edit

- **WHEN** a user edits, undoes or redoes a range with only a fraction of the objects visible
- **THEN** distant controls outside the viewport and its safety margin are skipped without changing row heights, hit geometry or authored content

#### Scenario: Reveal distant objects

- **WHEN** the viewport moves, changes size or changes scale
- **THEN** newly visible objects can be selected and moved at their displayed positions with their original identities

### Requirement: Verified Windows exFAT export

Blue SHALL support new offline exports to local Windows exFAT directories with verifiable identity, preserve competing files and refuse publication when ownership cannot be checked.

#### Scenario: Publish validated audio

- **WHEN** the composer exports to a free name on a verified local exFAT volume and the parent remains unchanged
- **THEN** the completed WAV retains its validated samples and private staging is cleaned up

#### Scenario: Refuse a changed destination

- **WHEN** the selected parent no longer matches or a competing file appears before publication
- **THEN** Blue refuses publication without replacing the competing entry or removing unrelated content

### Requirement: Desktop script highlighting

The desktop SHALL color JavaScript and Python source using the field's declared language independently of execution grants. It SHALL retain the source, focus, selection, draft, undo, dirty state and project XML when applying presentation alone.

#### Scenario: Author a script

- **WHEN** a composer opens or edits a typed Score script, library draft, Python note processor, Orchestra or Track instrument body, Blue Live script cell, Machine Script field or explicitly tagged External source in a dock or detached frame
- **THEN** the editor colors the appropriate JavaScript or Python tokens as text changes, including incomplete and Unicode input, without running source or requesting a grant

#### Scenario: Change source languages

- **WHEN** the author changes the selected target, language or mode
- **THEN** the active field uses the new grammar without carrying stale colors, retains Csound completion and snippet routing only where applicable, and keeps comments, command lines, console transcripts and unrecognized language fields plain

#### Scenario: Open a legacy External object

- **WHEN** an External object omits its syntaxType
- **THEN** use the model's Python default while leaving execution permissions and the separate command line untouched

### Requirement: Cumulative composition and recovery

The desktop composition study SHALL check the reopened authored state against earlier history and verify playback and output independently of the saved flag.

#### Scenario: Render after returning to a saved state

- **WHEN** the composer authors a nested study, saves, edits, undoes to clean and reopens
- **THEN** the playback and disk checks use that reopened study and cancellation leaves the prior output intact

### Requirement: Named action icons

The desktop SHALL use consistent bundled icons for compact add, remove, move, close, menu and Clips playback actions while exposing descriptive names independently of the artwork.

#### Scenario: Operate a compact action

- **WHEN** a user discovers an icon action by pointer, keyboard or assistive technology
- **THEN** the control retains its command name, disabled and focus behavior, and previous activation semantics
- **AND** icon sizing follows application zoom independently of label text

#### Scenario: Distinguish clip actions

- **WHEN** a clip or scene changes between available, queued and playing states
- **THEN** its action indicator and accessible name identify the current action and distinguish an empty slot from a stop marker

### Requirement: Actionable desktop layout recovery

The desktop SHALL explain failed layout restoration without blocking use of the recovered workspace or exposing raw errors.

#### Scenario: A saved layout cannot be used

- **WHEN** a workbench first needs a layout file that could not be read or accepted
- **THEN** it identifies the affected layout, explains session-only changes and points to Reset Windows without repeated prompts
- **AND** automatic writes preserve the rejected file until explicit reset and unrelated profiles can still persist changes

#### Scenario: Reset releases saved settings

- **WHEN** the current workbench or a sibling resets the layout
- **THEN** the notice stops reporting settings released by that reset
- **AND** a different profile’s panel layout stays protected and its visible notice still identifies that file

#### Scenario: A floating window fails to reopen

- **WHEN** the current workbench returns stranded panels to the dock during restoration
- **THEN** it gives one nonblocking notice explaining where to find the panels and how to float them again
- **AND** stale or cancelled restoration does not report a failure

### Requirement: Protect desktop dialog drafts

The desktop SHALL ignore backdrop clicks on shared modal dialogs by default. An explicit outside-dismiss opt-in MAY be used for transient choosers. Changed Mixer effect definitions, tempo and time signature maps, Note Processor chains and code, and Missing Audio replacement choices SHALL require confirmation before intentional dismissal by Escape, Cancel or an available close control. Clean drafts and simple decisions SHALL retain direct explicit dismissal.

#### Scenario: Preserve unsaved work

- **WHEN** the user clicks outside a changed editor or its confirmation
- **THEN** the draft and the active dialog remain open and no project action occurs

#### Scenario: Dismiss only the requested draft

- **WHEN** a user cancels a changed nested code editor
- **THEN** Keep Editing is the initial safe choice, Escape returns to editing and Discard Changes closes only that code editor without changing the chain or history

#### Scenario: Retire pending work

- **WHEN** a draft is retired or a pending Missing Audio validation completes after a cancellation request
- **THEN** stale decisions and work cannot publish, dismiss a replacement editor or change project history

### Requirement: Keyboard access to color and line choices

The desktop SHALL provide named, visibly focusable actions for preset colors and selectable inactive LineObject and ZakLineObject rows.

#### Scenario: Traverse and choose a preset

- **WHEN** the user tabs between color presets
- **THEN** focus identifies the preset by its hex value without changing the project
- **AND** Enter or Space activates the same choice as a click exactly once

#### Scenario: Inspect another line

- **WHEN** the user tabs to a selectable line and activates it with Enter or Space
- **THEN** the editor exposes that line's fields without editing the project
- **AND** focus movement alone leaves the selection and drafts intact

### Requirement: Desktop build identification

Blue SHALL show a short Git hash in About Blue and write one matching startup diagnostic to standard error on ordinary desktop launch. It SHALL include the application name, version, revision, build mode, platform and architecture. It SHALL use information embedded at build time and remain usable when no revision can be determined.

#### Scenario: Running a built application

- **WHEN** a user launches a build from a Git checkout outside that checkout and opens About Blue
- **THEN** the terminal and About identify the same source commit even if the checkout has changed
- **AND** opening other windows emits no extra startup line

#### Scenario: Missing revision

- **WHEN** the build has no usable Git revision
- **THEN** the app reports an unknown revision and starts normally

#### Scenario: Helper invocation

- **WHEN** the executable handles a package probe, worker or diagnostic invocation
- **THEN** the startup line does not change its output protocol

### Requirement: Windows offline progress delivery

The desktop SHALL read offline Windows progress independently of the slower diagnostic polling interval while preserving cancellable reader shutdown.

#### Scenario: Engine closes after reporting

- **WHEN** a Windows offline child writes progress and closes stdout
- **THEN** the reader forwards the final complete report before retiring normally

#### Scenario: Inherited writer

- **WHEN** the process owner cancels the reader while a writer remains open
- **THEN** the reader exits without requiring another report or end of file, including when more bytes are available

### Requirement: Modal project CSD inspection

The desktop SHALL present generated project CSD only through explicit screen inspection dialogs. Generated CSD MUST NOT appear as a dockable, floating or restorable panel or Window command.

#### Scenario: Project views

- **WHEN** a project opens in the default layout
- **THEN** an editable project starts on Score and a read-only project starts on Project Properties with diagnostics available
- **AND** opening either view grants no additional permissions

#### Scenario: Generate to screen

- **WHEN** the user requests a disk or realtime CSD on screen
- **THEN** the existing modal shows the current result or error, and closing it leaves the project layout and playback unchanged

#### Scenario: Restore old tabs

- **WHEN** an older layout contains the retired panel
- **THEN** the desktop keeps usable panels without showing the retired tab or leaving an empty initial read-only workspace

#### Scenario: Standalone CSD

- **WHEN** a standalone CSD is opened
- **THEN** its editable source, undo history and playback actions remain available

### Requirement: Shared desktop dialog frames

The desktop SHALL apply a consistent background, border, corner radius, scalable inset and entrance behavior to shared dialog frames. Edge-to-edge editors MAY own their internal spacing. Non-destructive confirmation actions in Effect, timing map, ruler and preset editors SHALL be visually distinct from cancellation.

#### Scenario: Open and operate a dialog

- **WHEN** a user opens a dialog at a supported zoom
- **THEN** the common frame appears without entrance motion and preserves accessible names, scrolling and the dialog's explicit close controls

#### Scenario: Confirm a staged edit

- **WHEN** a composer chooses between Cancel and OK in the ruler editor
- **THEN** the primary OK action follows Cancel and keyboard and pointer acceptance retain their behavior

### Requirement: Audio feedback follows confirmed content

The desktop SHALL distinguish unsaved project changes from differences against the same target last confirmed by the active engine. It SHALL hide idle audio actions and badges without a confirmed target or when content matches. A supported live code replacement MUST remain explicit.

#### Scenario: First compilation or missing target

- **WHEN** audio is off, the first load is pending, the engine has never seen this object or the owning session ends
- **THEN** no object modification badge or Apply to Audio control is presented for it

#### Scenario: Edit and restore

- **WHEN** a confirmed target changes
- **THEN** supported changes can be submitted explicitly and a matching receipt updates the baseline
- **AND** saving alone cannot acknowledge a change, undo to confirmed content clears the difference and stale replies cannot acknowledge later edits

### Requirement: Ordinary project edits belong to the project

The desktop SHALL group ordinary text edits for undo and incorporate them into the project without requiring a separate Apply command. The selected object's properties SHALL remain available for editing while its score text changes.

#### Scenario: Edit across views

- **WHEN** the composer edits a phrase and then changes its name or timing, selects another object or switches instruments
- **THEN** Blue keeps both edits, provides undo and redo and requires no text draft decision

#### Scenario: Keyboard history after renaming a phrase

- **WHEN** the composer changes a phrase’s text, renames the same object, then uses the standard Undo and Redo shortcuts
- **THEN** Undo restores the name followed by the text and Redo restores the text followed by the name
- **AND** no local replay or idle callback appends a duplicate edit, and unrelated inputs keep their own history

#### Scenario: Undo a settled project field

- **WHEN** the composer edits Title, Global Orchestra, Global Score or Tables in a clean project and pauses until the edit enters history
- **THEN** one focused Undo restores the saved value and clean state through a further pause and blur, and Redo restores the edit
- **AND** unpublished typing keeps its local history and a focused field cannot consume an unrelated or compound project step

#### Scenario: Preserve a pending change

- **WHEN** composition, invalid input or a stale target prevents settlement
- **THEN** Blue protects the input and prevents the conflicting change from overwriting another object

#### Scenario: Save and play

- **WHEN** the composer saves or starts a fresh ordinary performance immediately after typing
- **THEN** Blue uses the latest valid edits without requiring Apply, and only a successful save establishes the file savepoint

#### Scenario: Explicit decisions

- **WHEN** a composer edits ordinary project content inline or closes a Track instrument
- **THEN** valid edits remain in the project without an Apply or Discard prompt
- **AND** true modal edits, independent library saves and unsaved file decisions retain their explicit controls

### Requirement: Visible desktop text selection

The Rust desktop SHALL use an opaque Cobalt (#3870C5) fill and white text for selected text in ordinary fields, multiline text, syntax editors and Output. Selecting text SHALL preserve the contents, copying, focus behavior and all non-text selection colors.

#### Scenario: Select part of a field

- **WHEN** the composer selects part or all of Default Author
- **THEN** the selected characters have at least 4.5:1 contrast with the fill and the fill has at least 3:1 contrast with the field
- **AND** clearing the selection restores the ordinary field appearance

#### Scenario: Select source and output

- **WHEN** a selection spans syntax colors or part of an Output message
- **THEN** the selected characters share the field selection colors
- **AND** unselected content keeps its existing syntax or message styling

#### Scenario: A second window closes during field creation

- **WHEN** Blue creates an input in a surviving window during the same update that closes another window
- **THEN** the focused input shows white selected text on Cobalt
- **AND** focusing a new Csound editor still triggers opcode lookup

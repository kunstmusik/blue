## ADDED Requirements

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

## MODIFIED Requirements

### Requirement: Pattern row text fields

The desktop SHALL edit row names and multiline scores inside the docked pattern editor. It SHALL bind field drafts to the active row, preserve pending input across unrelated events and publish accepted changes through project history.

#### Scenario: Finish a field

- **WHEN** the user saves, confirms a name, changes row or leaves a valid field
- **THEN** the completed field is committed once, the view displays the resulting value and playback continues

#### Scenario: Cancel text or receive a stale event

- **WHEN** the user cancels with Escape or the old field sends a delayed completion
- **THEN** no unintended edit reaches the old or new row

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

### Requirement: PatternObject in the score editor

The desktop SHALL show the selected placed PatternObject in the existing Score Object Editor with the reference grid, row controls, score preview and common object properties. It SHALL protect pending project text and keep a running pass playing when a pattern edit commits.

#### Scenario: Select and paint

- **WHEN** a composer selects a pattern and clicks or paints its grid
- **THEN** the beat ruler, row headers and step display stay aligned and one accepted gesture creates one undoable edit

#### Scenario: Cancel a stroke

- **WHEN** a composer presses Escape, releases outside, changes focus or loses the original viewport or binding before release
- **THEN** the preview clears without applying to this or a later selection

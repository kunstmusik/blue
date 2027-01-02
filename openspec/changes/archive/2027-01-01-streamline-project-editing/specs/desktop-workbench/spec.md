## ADDED Requirements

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

## MODIFIED Requirements

### Requirement: Project document identity in the main window

The owning window SHALL show `Blue - <filename>` for a saved project and `Blue - <filename> - [modified]` for one with unsaved changes on every desktop. The filename SHALL include the extension. A project without a file SHALL show `Blue - New Project - [UNSAVED PROJECT]` until its first save. Read-only previews SHALL retain their read-only indication. Active editable project drafts and unsaved history SHALL drive the native document-edited flag independently of whether a path exists.

#### Scenario: Cancel close after editing

- **WHEN** the composer edits a saved project and cancels closing it
- **THEN** the modified title and native edited indication remain in place

#### Scenario: Returning to the saved version

- **WHEN** all pending project inputs are settled and a save or history traversal returns a document to its clean state
- **THEN** the edited indication clears, the title follows the current filename including a new Save As destination and updating the indicator adds no history action

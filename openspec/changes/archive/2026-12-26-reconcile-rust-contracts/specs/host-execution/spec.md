## MODIFIED Requirements

### Requirement: MCP edits and playback control

An authorized MCP client SHALL be able to edit the active project, control its playback and render it to a new file only while the user allows it.

#### Scenario: Allowed edit

- **WHEN** the user allowed editing and a client changes an instrument with the current revision
- **THEN** the change is one undoable step, is heard live where the running pass can take it and otherwise at the next Play, and does not stop a healthy pass. A terminal playback failure preserves the committed edit

#### Scenario: Stale edit

- **WHEN** a client sends an edit for an older revision
- **THEN** it is refused and the project is unchanged

#### Scenario: Not allowed

- **WHEN** the user has not allowed editing or playback
- **THEN** the call has no effect and its answer says that permission was not given

#### Scenario: Render to disk

- **WHEN** the user allowed rendering and a client names a new WAV file
- **THEN** Blue renders it into the project folder or a folder that the user picks

#### Scenario: Existing file

- **WHEN** the named file exists or the name leaves the folder
- **THEN** the call is refused and no file changes

#### Scenario: Client writes a script

- **WHEN** a client adds or changes a script in a project whose scripts were allowed
- **THEN** that script does not run until the user allows the project's scripts again

#### Scenario: Scripts

- **WHEN** a client with both permissions plays a project whose scripts were not allowed
- **THEN** no script starts

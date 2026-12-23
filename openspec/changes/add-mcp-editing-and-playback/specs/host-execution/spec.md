## ADDED Requirements

### Requirement: MCP edits and playback control

An authorized MCP client SHALL be able to edit the selected project and control its playback only while the user allows it.

#### Scenario: Allowed edit

- **WHEN** the user allowed editing and a client changes an instrument with the current revision
- **THEN** the change is one undoable step and is heard under the same rules as an edit in the window

#### Scenario: Stale edit

- **WHEN** a client sends an edit for an older revision
- **THEN** it is refused and the project is unchanged

#### Scenario: Not allowed

- **WHEN** the user has not allowed editing or playback
- **THEN** the call has no effect and its answer says that permission was not given

#### Scenario: Scripts

- **WHEN** a client with both permissions plays a project whose scripts were not allowed
- **THEN** no script starts

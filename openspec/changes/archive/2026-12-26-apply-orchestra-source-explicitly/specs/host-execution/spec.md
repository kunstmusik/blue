## MODIFIED Requirements

### Requirement: Scheduled BlueSynthBuilder body replacement

Blue SHALL admit a stable numeric BlueSynthBuilder with fixed scalar controls to scheduled instrument body replacement on explicit Apply to Audio.

#### Scenario: Accepted instrument

- **WHEN** only the eligible body changes and the composer explicitly applies it to audio
- **THEN** held voices continue and new attacks use the new body

#### Scenario: Changed dependency

- **WHEN** the startup control or global dependencies change
- **THEN** body publication is refused without replacing the running voice

### Requirement: MCP edits and playback control

An authorized MCP client SHALL be able to edit the active project, control its playback and render it to a new file only while the user allows it.

#### Scenario: Allowed edit

- **WHEN** the user allowed editing and a client changes an instrument with the current revision
- **THEN** the change is one undoable step, keeps changed Orchestra source pending until the composer uses Apply to Audio or starts a new performance, and does not stop a healthy pass. A terminal playback failure preserves the committed edit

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

## ADDED Requirements

### Requirement: Confirm scheduled Orchestra assignment publication

The managed scheduler SHALL qualify each explicit Orchestra assignment request against the active owner, startup dependencies, metering decision, applied Score and confirmed definition. It MUST distinguish request identity from the project revision and reconcile the engine's actual base and outcome before reporting a new definition.

#### Scenario: Saved text and explicit retry

- **WHEN** an eligible saved body is applied or the same version is explicitly retried after definitive refusal
- **THEN** the request has a fresh identity without a fabricated project edit and stale or conflicting submissions cannot replace another owner's source

#### Scenario: Acknowledgement and rollback

- **WHEN** the engine adopts a body after the editor was detached or restores the preceding definition after initialization failure
- **THEN** the active scheduler reconciles the actual sounding request and reports the restored version on rollback without issuing another change

#### Scenario: Lost confirmation

- **WHEN** adoption or the sounding base cannot be established
- **THEN** Blue retires the uncertain pass, preserves project edits and never blindly retries or attributes the result to another pass

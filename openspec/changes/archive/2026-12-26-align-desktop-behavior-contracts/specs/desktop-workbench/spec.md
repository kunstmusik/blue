## MODIFIED Requirements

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

### Requirement: Restart local OSC without losing a running listener

Blue SHALL allow explicit restart of the active all-IPv4 OSC listener from Settings and keep the old service on replacement failure.

#### Scenario: Bind failure

- **WHEN** the new listener cannot bind
- **THEN** the original continues listening and the user sees a diagnostic

#### Scenario: Restart

- **WHEN** a listener is restarted successfully
- **THEN** Blue discards pending decoded commands and bounds the drain of unread datagrams without guaranteeing which side of the restart a packet in flight will reach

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

## ADDED Requirements

### Requirement: Project document identity in the main window

Blue SHALL show the project filename or Untitled, read-only mode when applicable and the Blue application name in the owning window. Active editable project drafts and unsaved history SHALL drive the native document-edited flag. On platforms without the macOS edited indicator Blue SHALL also mark a dirty title with an asterisk.

#### Scenario: Returning to the saved version

- **WHEN** all pending project inputs are settled and a save or history traversal returns a document to its clean state
- **THEN** the edited indication clears, the title follows the current filename including a new Save As destination and updating the indicator adds no history action

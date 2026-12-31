## MODIFIED Requirements

### Requirement: Playback derives from committed state

The editing session MUST invalidate generated CSD on commit, undo or redo. An edit by the user or an MCP client MUST NOT stop a healthy pass. Loss of trustworthy controls or observations MUST retire the affected pass without undoing the committed change. The running pass takes what a verified live reconciliation contract admits. Everything else waits for the next Play. Failed regeneration MUST disable fresh playback until recovery.

#### Scenario: Edit produces an invalid score

- **WHEN** regeneration fails after an edit
- **THEN** the session reports the failure and cannot play the previous snapshot

#### Scenario: Commit, undo or redo a compatible live control

- **WHEN** a changed manual value or gate vector is compatible with the current performance
- **THEN** history advances as usual and the active run reconciles the new committed state. A pass that is still starting follows the new revision once it sounds

#### Scenario: Update or defer a committed automation edit

- **WHEN** an automation-only edit, undo or redo commits while a compatible compiled Score is sounding
- **THEN** an eligible definition update reconciles the current run. If live update is unsafe and the retained run remains valid, it keeps its established authority with a replay-required diagnostic. The committed edit and its exact inverse remain independently saveable

#### Scenario: Commit a control value the pass cannot take

- **WHEN** a control edit, undo or redo changes a value that is compiled into a healthy running pass
- **THEN** playback continues unchanged, the edit is saved in history and a notice says that it is heard on the next Play

#### Scenario: MCP edit the pass cannot take

- **WHEN** an MCP client commits an edit that a healthy running pass cannot take
- **THEN** playback continues unchanged, the edit is saved in history and the result says that it is heard on the next Play

#### Scenario: Edit the score or an instrument during playback

- **WHEN** any other edit, undo or redo commits during a healthy pass
- **THEN** playback continues, the edit is saved in history, a notice says that it is heard on the next Play if it changes the sound, and the controls of the pass stay live

### Requirement: Explicit safe saving

GPUI MUST open a positional project path read-only unless --edit-project is selected. Welcome and File → Open request editable projects. Edit mode SHALL apply pending edits before staging canonical XML, check for changed source bytes, refuse symlinks and read-only files and move the savepoint only after successful atomic replacement.

#### Scenario: Competing writer

- **WHEN** an external update is detected before replacement
- **THEN** save fails with the external content intact and local edits available for recovery

#### Scenario: Late close confirmation

- **WHEN** the draft or committed revision changes while closing a dirty window
- **THEN** a stale confirmation cannot discard the new work

### Requirement: Mixer edits during playback

A Mixer edit MUST NOT stop a healthy pass. Untrusted playback state MUST retire the pass while preserving the edit. An edit that the running pass cannot take MUST be saved for the next Play with a notice, and the other controls MUST stay live.

#### Scenario: Change that needs another Mixer layout

- **WHEN** during a healthy pass a composer adds, moves, duplicates, edits or removes an effect or Send, or changes an output or a Send destination that the pass cannot change live
- **THEN** playback continues, a notice says that the change is heard at the next Play, and faders, Mute, Solo and the controls of the remaining effects still work

#### Scenario: Undo during playback

- **WHEN** such an edit is undone during the same pass
- **THEN** the controls it affected are live again

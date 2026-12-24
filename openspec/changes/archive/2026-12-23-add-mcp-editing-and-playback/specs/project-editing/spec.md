## MODIFIED Requirements

### Requirement: Playback derives from committed state

The editing session MUST invalidate generated CSD on commit, undo or redo. A control edit MUST NOT stop playback. An edit made by an MCP client MUST NOT stop playback. Any other edit MUST stop playback unless a verified live reconciliation contract admits it. Failed regeneration MUST disable fresh playback until recovery.

#### Scenario: Edit produces an invalid score

- **WHEN** regeneration fails after an edit
- **THEN** the session reports the failure and cannot play the previous snapshot

#### Scenario: Commit, undo or redo a compatible live control

- **WHEN** a changed manual value or gate vector is compatible with the current performance
- **THEN** history advances as usual and the active run reconciles the new committed state. Pending startup for an obsolete revision is still cancelled

#### Scenario: Update or defer a committed automation edit

- **WHEN** an automation-only edit, undo or redo commits while a compatible compiled Score is sounding
- **THEN** an eligible definition update reconciles the current run. If live update is unsafe and the retained run remains valid, it keeps its established authority with a replay-required diagnostic. The committed edit and its exact inverse remain independently saveable

#### Scenario: Commit a control value the pass cannot take

- **WHEN** a control edit, undo or redo changes a value that is compiled into the running pass
- **THEN** playback continues unchanged, the edit is saved in history and a notice says that it is heard on the next Play

#### Scenario: MCP edit the pass cannot take

- **WHEN** an MCP client commits an edit that the running pass cannot take
- **THEN** playback continues unchanged, the edit is saved in history and the result says that it is heard on the next Play

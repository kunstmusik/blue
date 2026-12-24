## MODIFIED Requirements

### Requirement: Playback derives from committed state

The editing session MUST invalidate generated CSD on commit, undo or redo. An edit MUST NOT stop playback, whether the user or an MCP client makes it. The running pass takes what a verified live reconciliation contract admits. Everything else waits for the next Play. Failed regeneration MUST disable fresh playback until recovery.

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

- **WHEN** a control edit, undo or redo changes a value that is compiled into the running pass
- **THEN** playback continues unchanged, the edit is saved in history and a notice says that it is heard on the next Play

#### Scenario: MCP edit the pass cannot take

- **WHEN** an MCP client commits an edit that the running pass cannot take
- **THEN** playback continues unchanged, the edit is saved in history and the result says that it is heard on the next Play

#### Scenario: Edit the score or an instrument during playback

- **WHEN** any other edit, undo or redo commits while a pass plays
- **THEN** playback continues, the edit is saved in history, a notice says that it is heard on the next Play if it changes the sound, and the controls of the pass stay live

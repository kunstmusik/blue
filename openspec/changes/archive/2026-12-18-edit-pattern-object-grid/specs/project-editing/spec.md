## ADDED Requirements

### Requirement: Reversible PatternObject steps and row mute

Native and WASM documents SHALL expose revision-bound pattern steps, row mute and common object properties for directly placed PatternObjects on supported layers and tracks, including inside PolyObjects. A paint stroke SHALL be atomic and reversible.

#### Scenario: Paint and reload an existing pattern

- **WHEN** a composer enables steps or mutes a row in a placed pattern
- **THEN** only the requested values change, XML reopens with the same rhythm and generated realtime and disk CSD agree with the reference
- **AND** undo and redo restore each state with the same placement identity

#### Scenario: Invalid or ineffective edits

- **WHEN** a batch includes an invalid cell, stale revision, foreign or unsupported target, or only unchanged values
- **THEN** the document and existing undo and redo state remain unchanged

## MODIFIED Requirements

### Requirement: Docked GenericScore editing

When an editable project has a GenericScore, the workbench SHALL display a dockable Score Object Editor with the selected object's name and Csound text. It MUST keep score columns intact with horizontal scrolling and share one target-bound draft with project history. Read-only projects MUST NOT gain a writable score editor. Projects without a GenericScore MUST NOT gain writable GenericScore text. Other supported placed object families can use the same dock for their own editors.

#### Scenario: Pick from timeline or list

- **WHEN** a composer accepts a GenericScore selection with the editor hidden or behind Output
- **THEN** the workbench reveals the editor in its current dock, focuses the matching text and leaves other project data unchanged

#### Scenario: Cancel while the editor is hidden

- **WHEN** a composer cancels a switch from a pending draft with the editor hidden
- **THEN** the current target and draft survive and the dock remains hidden

#### Scenario: Continue editing

- **WHEN** a composer applies or saves a score edit, changes app zoom or resets layout
- **THEN** the score panel retains its text and selection for the same target while Apply and Save follow the existing history and savepoint rules

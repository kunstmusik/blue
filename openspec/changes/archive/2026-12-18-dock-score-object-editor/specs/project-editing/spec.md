## ADDED Requirements

### Requirement: Docked GenericScore editing

When an editable project has a GenericScore, the workbench SHALL display a dockable Score Object Editor with the selected object's name and Csound text. It MUST keep score columns intact with horizontal scrolling and share one target-bound draft with project history. Read-only projects and projects without a GenericScore MUST NOT gain a writable score editor.

#### Scenario: Pick from timeline or list

- **WHEN** a composer accepts a GenericScore selection with the editor hidden or behind Output
- **THEN** the workbench reveals the editor in its current dock, focuses the matching text and leaves other project data unchanged

#### Scenario: Cancel while the editor is hidden

- **WHEN** a composer cancels a switch from a pending draft with the editor hidden
- **THEN** the current target and draft survive and the dock remains hidden

#### Scenario: Continue editing

- **WHEN** a composer applies or saves a score edit, changes app zoom or resets layout
- **THEN** the score panel retains its text and selection for the same target while Apply and Save follow the existing history and savepoint rules

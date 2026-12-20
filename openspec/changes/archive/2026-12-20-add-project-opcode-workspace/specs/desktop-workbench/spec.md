## ADDED Requirements

### Requirement: Edit existing project UDOs from a dockable workspace

An editable project SHALL expose one on-demand UDOs panel through Window and Cmd/Ctrl+3, list its definitions in order and edit the selected definition's Code and Comments through project history.

#### Scenario: Select an overload

- **WHEN** the user selects the second of two same-name rows
- **THEN** the matching declaration, style, input form, body and comments are shown and the first definition is unchanged
- **AND** selecting another row after a valid edit publishes once and preserves the selected identity through undo and redo

#### Scenario: Protect unfinished edits

- **WHEN** a draft is composing, invalid, stale or in conflict with another owner
- **THEN** a command cannot publish it against a different definition or silently discard text or the redo branch
- **AND** cancellation leaves authored data unchanged

#### Scenario: Save from a detached frame

- **WHEN** the panel is floating and a user edits a definition and saves
- **THEN** only its owning project records the change, the saved file reopens with the edited text and the panel shortcut focuses that same frame

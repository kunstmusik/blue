## ADDED Requirements

### Requirement: Recoverable workbench preferences

The desktop SHALL remember versioned panel layouts and floating frames independently of project files and undo history. It MUST validate stored preferences against available panels and displays and reuse the new session's live views. Reset Windows SHALL retire child windows and restore a usable default without discarding project buffers.

#### Scenario: Reopen an arranged workspace

- **WHEN** a compatible project window opens after a layout change and restart
- **THEN** dock order, splits, active tabs, sizes, minimized state, floating frames and return positions are restored without duplicate ownership

#### Scenario: Safe recovery

- **WHEN** the layout is damaged, a display disappears or a frame cannot reopen
- **THEN** Blue recovers a reachable layout and keeps the document usable

#### Scenario: Durable reset

- **WHEN** a user resets a layout with floating frames and an unsaved project buffer
- **THEN** the frames retire, the buffer and its history survive and a subsequent launch starts with the default arrangement

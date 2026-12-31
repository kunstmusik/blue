## MODIFIED Requirements

### Requirement: Recoverable workbench preferences

The desktop SHALL remember versioned panel layouts, floating frames, top-level window bounds and display state, and internal split locations independently of project files and undo history. It MUST validate stored state against available panels and displays and reuse live views. Reset Windows SHALL retire floating dock frames and restore default windows, splits, and layouts without discarding project buffers.

#### Scenario: Reopen an arranged workspace

- **WHEN** a compatible project window opens after a layout, window bounds, or split-location change and restart
- **THEN** dock order, splits, active tabs, sizes, minimized state, floating frames, return positions, window bounds/display state, and committed internal split sizes are restored without duplicate ownership

#### Scenario: Safe recovery

- **WHEN** the layout or window-layout file is damaged, a display disappears or a frame cannot reopen
- **THEN** Blue recovers a reachable layout and visible window bounds and keeps the document usable

#### Scenario: Durable reset

- **WHEN** a user resets windows with floating frames, resized splits, open secondary windows, and an unsaved project buffer
- **THEN** floating dock frames retire, persisted window bounds and split locations clear, open windows and live splitters reset to defaults, the buffer and its history survive, and a subsequent launch starts with default arrangements

## ADDED Requirements

### Requirement: Persisted top-level window bounds and session editor bounds

The desktop SHALL persist normal bounds and display state (`normal`, `maximized`, `fullscreen`) for `main` and `settings` windows in `window-layout.json` (`version: 1`) using shared multi-display and macOS inset recovery, enforce a minimum size on main windows, and keep session-only per-target bounds for floating Effect Interface and Track Instrument windows.

#### Scenario: Reopen main and settings windows at saved bounds and display state

- **WHEN** a user moves, resizes, maximizes, or enters fullscreen in the main or Settings window, restarts Blue, and reopens the window
- **THEN** the window restores its saved bounds and display state (with windowed normal bounds preserved beneath maximized/fullscreen) and leaves the About window non-persistent

#### Scenario: Recover windows when a saved display disconnects or bounds are invalid

- **WHEN** a saved display UUID is unavailable or a window entry has off-screen, non-finite, or undersized bounds
- **THEN** the window opens clamped onto an available display or centered at its default size while preserving valid sibling entries

#### Scenario: Minimized windows do not overwrite saved normal bounds

- **WHEN** a main or Settings window is minimized
- **THEN** its previously saved normal bounds and display state remain unchanged on disk

#### Scenario: Effect interface and track instrument windows remember bounds for the session

- **WHEN** a user resizes or moves an Effect Interface or Track Instrument window, closes it, and reopens the same target in the same project session
- **THEN** it reopens at its session bounds clamped to an available display, is never written to disk, and is forgotten on project close/replace, target removal, or Reset Windows

### Requirement: Interactive and persisted internal split panes

The desktop SHALL provide interactive, accessible, keyboard-resizable split dividers and persist committed locations in `window-layout.json` (`version: 1`) for all 10 Electron `SplitId`s: `score.main`, `orchestra.outer`, `udo.workspace.outer`, `bsb.interface.properties`, `piano-roll.field-editor`, `soundfont-viewer.tables`, `pattern-object.layers`, `pattern-object.score`, `line-object.lines`, and `zak-line-object.lines`.

#### Scenario: Every registered workspace and editor split pane is interactively resizable

- **WHEN** a user opens Score, Orchestra, UDO Workspace, BSB Interface Designer, Piano Roll (with field lane), SoundFont Viewer, PatternObject, LineObject, or ZakLineObject
- **THEN** each corresponding divider can be dragged with the pointer within its minimum pane bounds matching Electron

#### Scenario: Committed split locations persist across restarts without clobbering on narrow viewports

- **WHEN** a user commits a split resize, narrows the window below the sum of preferred sizes, and restarts Blue
- **THEN** display clamps transiently while narrowed, the committed logical size remains intact on disk, and the reopened pane restores the committed size when space allows

#### Scenario: Cancelled split drags leave persisted locations and project history unchanged

- **WHEN** a user starts dragging a split divider and cancels via Escape, focus blur, window deactivation, mouse exit, app zoom, or geometry change
- **THEN** the divider returns to its baseline, no disk write is triggered, and project history stays clean

#### Scenario: Responsive splits keep horizontal and vertical sizes independent

- **WHEN** a user resizes `orchestra.outer` or `soundfont-viewer.tables` in its horizontal layout and later in its stacked/vertical layout
- **THEN** both orientations are persisted independently without overwriting each other

#### Scenario: Keyboard resize and accessibility attributes work on every split divider

- **WHEN** a user focuses any of the 10 split dividers and presses arrow keys, Shift+arrow, Home, or End
- **THEN** the divider exposes `Role::Splitter`, an accessible label, and current value, adjusts and commits its extent within bounds, and persists the committed location

#### Scenario: Reset Windows restores default window bounds and split locations across open windows

- **WHEN** a user invokes `Window → Reset Windows` while multiple windows and editors are open
- **THEN** persisted `window-layout.json` and active workbench layout clear, inactive windows do not write stale state back, all live splitters return to defaults, open main/settings/editor windows return to default bounds, and unsaved project drafts and history remain intact

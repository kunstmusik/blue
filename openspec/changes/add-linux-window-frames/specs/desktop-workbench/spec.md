## ADDED Requirements

### Requirement: Window frames without desktop decorations

Every Blue window SHALL show its title and working minimize, maximize and close controls when the desktop does not draw a frame.

#### Scenario: Desktop without window frames

- **WHEN** a window opens on a Linux desktop that leaves the frame to the application
- **THEN** it shows one title bar that moves, maximizes and closes the window

#### Scenario: Resize without desktop frames

- **WHEN** a user drags a side or corner of a resizable window
- **THEN** the window resizes and the content below the pointer receives no press

#### Scenario: Desktop with window frames

- **WHEN** the desktop draws the frame
- **THEN** Blue adds no second title bar

### Requirement: Floated panels without a menu bar

A floated panel SHALL NOT repeat the application menu bar and SHALL keep the project's keyboard shortcuts.

#### Scenario: Float a panel

- **WHEN** a user floats a panel on Linux or Windows
- **THEN** its window has no menu bar and the shortcuts for Save, Undo and Play still work

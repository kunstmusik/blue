## ADDED Requirements

### Requirement: Qualify Tracker note entry across keyboard layouts

Tracker SHALL follow Electron’s note and shortcut interpretation on qualified keyboard layouts while respecting text input ownership.

#### Scenario: Logical key

- **WHEN** a supported note character is entered on either documented layout with the note grid focused
- **THEN** the pitch and cursor motion match Electron for that character

#### Scenario: Composition and commands

- **WHEN** an IME, text field or reserved shortcut owns the keystroke
- **THEN** the grid does not insert a note or change octave as a side effect

## ADDED Requirements

### Requirement: Project scoped panel commands

Each workbench SHALL keep one live view per supported stable panel key. Window commands, shortcuts and programmatic reveals MUST select its tab, open its dock and recover a closed tab at the remembered position when available. Explicit focus commands MUST address only the target workbench and SHALL retain project drafts without creating layout history. Existing inline fields SHALL keep their blur semantics. A rejected field MUST remain available for correction or cancellation.

#### Scenario: Reopening a tab

- **WHEN** the user moves a tab, closes it and invokes its Window command twice
- **THEN** one copy occupies its previous group and index if possible, or its surviving region or default group, with the existing editor state

#### Scenario: Keyboard focus

- **WHEN** a project editor has focus, validation permits leaving and the user invokes a supported panel accelerator
- **THEN** the requested panel is visible and focused, other projects are unchanged and window close still follows the normal project guard

#### Scenario: Initial panels

- **WHEN** a new project workbench opens
- **THEN** Score is active and Orchestra is available on demand without placeholder commands for missing editors

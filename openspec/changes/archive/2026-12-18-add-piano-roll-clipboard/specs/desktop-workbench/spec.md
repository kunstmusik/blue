## ADDED Requirements

### Requirement: Local piano note clipboard and context menu

The focused Notes surface SHALL offer Copy, Cut, Paste, Remove and Select All through its context menu and local keyboard commands. Its clipboard SHALL survive changing placements within one project window independently of text and score clipboards.

#### Scenario: Copy and reuse selected notes

- **WHEN** a composer copies selected notes with Cmd or Ctrl plus C and pastes with Cmd or Ctrl plus V
- **THEN** the phrase is appended once at the most recent grid press or at beat zero and pitch 8.00 if unset
- **AND** Cmd or Ctrl plus a click in empty space pastes there, and right-click sets the target without changing the selection
- **AND** copy leaves project state alone and successful paste commits one edit while keeping any surviving selected notes

#### Scenario: Cut and reject stale commands

- **WHEN** a composer uses Cut or Cmd or Ctrl plus X on a valid selection
- **THEN** removal and clipboard publication succeed together and one undo restores the original notes
- **AND** dismissal, loss of ownership, stale or read-only edits and failed commands leave history, playback and clipboard intact
- **AND** text focus, other project windows and the score retain their own clipboard handling

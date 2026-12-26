## ADDED Requirements

### Requirement: Score canvas interruption and Follow shortcut ownership

The desktop SHALL stop only the owning project's confirmed standalone selection audition on Score canvas mouse down before processing that same gesture. It SHALL apply the Follow shortcut once per eligible press to the owning project.

#### Scenario: Continue editing during a standalone audition

- **WHEN** the user presses an object or empty Score canvas during confirmed standalone audition playback
- **THEN** stop that audition before the same press selects, starts a move or resize, or starts a marquee

#### Scenario: Ignore excluded surfaces and stale stops

- **WHEN** the press targets a popup, layer resize handle or ruler, or the captured run has changed
- **THEN** leave playback intact
- **AND** never interrupt preparation, shared-session auditions, ordinary playback or another project

#### Scenario: Follow from a project or its detached Score

- **WHEN** the user presses Cmd+Shift+F on macOS or Ctrl+Shift+F elsewhere outside text input
- **THEN** toggle Follow once and reflect it in the owning project's menu and toolbar without changing history or follow-on-start
- **AND** bare F, held repeats and text editing do not toggle Follow

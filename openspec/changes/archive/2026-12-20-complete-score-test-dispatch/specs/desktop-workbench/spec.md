## ADDED Requirements

### Requirement: Family specific score previews

Blue SHALL expose the applicable editor Test controls and route the selected draft through isolated note generation or an explicit runtime diagnostic.

#### Scenario: Local result

- **WHEN** a supported object is tested
- **THEN** the selected notes appear in Generated Score without changing history or starting playback

#### Scenario: Unavailable runtime

- **WHEN** a command requires an ungranted service
- **THEN** an explicit diagnostic replaces any stale output without executing the command

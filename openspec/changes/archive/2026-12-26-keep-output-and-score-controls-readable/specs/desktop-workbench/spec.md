## ADDED Requirements

### Requirement: Output reading position and Score control verification

Output SHALL follow appends at the end and preserve the reader’s position elsewhere. Score controls SHALL expose visible keyboard focus and activation without disrupting text input.

#### Scenario: Read earlier messages

- **WHEN** a new line arrives while the reader is away from the bottom
- **THEN** the visible context is preserved where retained in the buffer

#### Scenario: At the end

- **WHEN** the user returns to the end or clears the view
- **THEN** subsequent messages are visible without exposing cleared output

#### Scenario: Keyboard controls

- **WHEN** focus traverses enabled Score actions
- **THEN** the focused command is identifiable and can be invoked from the keyboard

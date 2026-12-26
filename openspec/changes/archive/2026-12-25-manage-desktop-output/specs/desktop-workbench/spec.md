## ADDED Requirements

### Requirement: Output log commands and focus

The Output pane SHALL support copying and clearing displayed messages without modifying project history or losing later messages.

#### Scenario: Clear while active

- **WHEN** the user clears the log and the engine appends more output
- **THEN** previously cleared text stays hidden and later messages remain visible

#### Scenario: Copy output

- **WHEN** the user invokes Copy for available log text
- **THEN** the clipboard receives the text and the project stays unchanged

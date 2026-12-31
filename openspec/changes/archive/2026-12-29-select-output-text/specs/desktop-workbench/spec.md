## MODIFIED Requirements

### Requirement: Output log commands and focus

The Output pane SHALL support copying and clearing displayed messages without modifying project history or losing later messages.

#### Scenario: Clear while active

- **WHEN** the user clears the log and the engine appends more output
- **THEN** previously cleared text stays hidden and later messages remain visible

#### Scenario: Copy output

- **WHEN** the user invokes Copy for available log text
- **THEN** the clipboard receives the text and the project stays unchanged

#### Scenario: Select Output text

- **WHEN** a composer drags in either direction across characters or lines, or double-clicks a word in a docked, detached or preview Output surface
- **THEN** visibly select the corresponding Unicode text even after horizontal scrolling, and copy only that range through the platform shortcut or Edit menu without intercepting neighboring editors

#### Scenario: Keep the selected stream separate

- **WHEN** the composer selects status, syntax, diagnostics, a project notice, Project Messages or engine text
- **THEN** copy only from that source, preserve Select All, Copy All and Clear, and never modify project history

#### Scenario: Read during output delivery

- **WHEN** more output arrives during selection
- **THEN** preserve the reading position and remaining selection, trim evicted content and exclude fresh deliveries, and discard obsolete ranges on replacement or Clear

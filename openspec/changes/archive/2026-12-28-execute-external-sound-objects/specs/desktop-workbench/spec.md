## ADDED Requirements

### Requirement: External command permission prompt and settings

Blue SHALL ask before executing a project's `External` commands, display the shell-execution warning before project text, list the sanitized unique command lines, and remember an answer only for the same saved project file and unchanged command/text fingerprint.

#### Scenario: First use

- **WHEN** a user plays, renders, previews, or tests a project containing a non-empty `External` sound object or `Machine(EXTERNAL)` object
- **THEN** Blue shows the shell-execution warning before any project text, lists the sanitized command lines, and offers `Don't Allow`, `Allow Once`, and (for saved projects without unsaved External edits) `Always Allow`

#### Scenario: Changed command or text

- **WHEN** any `External` command line or input text body changes after `Always Allow`
- **THEN** Blue invalidates the remembered grant and asks again before running it

#### Scenario: Unattended or MCP request

- **WHEN** an unattended render or MCP call needs `External` permission that is not granted
- **THEN** it fails with `EXECUTION_REQUIRED` without opening a prompt

#### Scenario: Withdrawal and revocation

- **WHEN** the user withdraws External permission in Project Properties or removes it in Settings → Scripts
- **THEN** running and waiting External work is cancelled and future runs ask again

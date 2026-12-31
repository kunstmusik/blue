## ADDED Requirements

### Requirement: Project JavaScript console

Blue SHALL evaluate one command at a time in an isolated project console and support reset.

#### Scenario: State

- **WHEN** the user evaluates two commands in one authorized console
- **THEN** the second command can read the first command’s definitions

#### Scenario: Reset

- **WHEN** the user resets during evaluation
- **THEN** the previous session cannot publish further results or share bindings with the new session

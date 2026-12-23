## ADDED Requirements

### Requirement: Script permission from the user

The host SHALL run a project's scripts only after the user allowed that kind of script for that project, in Blue or through a launch option, and MUST NOT take permission from a project file.

#### Scenario: Not allowed

- **WHEN** an action needs a script that the user has not allowed
- **THEN** no script host starts before the user answers

#### Scenario: One kind allowed

- **WHEN** the user allowed JavaScript and a project also contains Python
- **THEN** Python still needs its own permission

#### Scenario: Unattended request

- **WHEN** a Repeat beat, OSC message or MCP request needs a script that was not allowed
- **THEN** no prompt opens and the part that needs the script does not run, with a message; the rest goes on

#### Scenario: Launch option

- **WHEN** Blue starts with `--javascript` or `--java-jar` for a project
- **THEN** that kind of script is allowed for the project in that run and nothing is stored

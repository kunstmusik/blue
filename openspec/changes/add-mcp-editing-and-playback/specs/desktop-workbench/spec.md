## ADDED Requirements

### Requirement: MCP permission prompt

Blue SHALL ask before an MCP client first edits a project, controls its playback or renders it to disk, and MUST treat no answer as a refusal.

#### Scenario: First edit

- **WHEN** a client with a valid token calls an editing tool
- **THEN** Blue names the client and the project and offers Don't Allow, Allow Once and Allow Until MCP Stops

#### Scenario: Permission ends

- **WHEN** MCP stops, the project is replaced or the user withdraws the permission
- **THEN** the next call that needs it asks again

#### Scenario: Repeated requests

- **WHEN** a client keeps calling after a refusal
- **THEN** no further prompt appears for 30 seconds

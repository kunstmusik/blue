## ADDED Requirements

### Requirement: Read-only MCP inspection

An authorized MCP client SHALL be able to read an instrument, generate a CSD and read project resources of the selected project without changing it.

#### Scenario: Read an instrument

- **WHEN** a client calls `get_instrument` with a listed instrument
- **THEN** it receives the committed instrument in Electron's form

#### Scenario: Generate a CSD

- **WHEN** a client calls `generate_csd` for a project without scripts
- **THEN** it receives the CSD that disk rendering would use

#### Scenario: Project that needs a script

- **WHEN** a client calls `generate_csd` for a project that needs a script, Java or an external command
- **THEN** the call fails with the reason and nothing runs

#### Scenario: Missing credential

- **WHEN** a request has no valid token or a foreign Origin
- **THEN** it is refused before any project data is read

### Requirement: MCP port fallback

The MCP server SHALL use the next free port within a bounded range when its preferred port is taken, on the loopback address only.

#### Scenario: Preferred port taken

- **WHEN** another program uses the preferred port
- **THEN** the server listens on another port and reports it

### Requirement: OSC from other computers

While the OSC setting is on, the host SHALL accept OSC transport and Blue Live messages from any IPv4 interface and MUST NOT offer project data or edits through OSC.

#### Scenario: Message from another computer

- **WHEN** another computer sends `/score/play`
- **THEN** the active project plays as if the user had pressed Play

#### Scenario: Unknown or oversized message

- **WHEN** a sender floods the port or sends malformed packets
- **THEN** they are dropped within the existing limits and playback and the interface continue

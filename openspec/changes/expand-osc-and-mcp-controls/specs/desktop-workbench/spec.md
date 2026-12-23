## ADDED Requirements

### Requirement: Remembered control ports and client configuration

The desktop SHALL remember the preferred OSC and MCP ports and let the user copy an MCP client configuration while the server runs.

#### Scenario: Reopen the application

- **WHEN** a user changes a preferred port and reopens the application
- **THEN** the port is kept, no server is running and no credential was saved

#### Scenario: Copy a configuration

- **WHEN** the server listens and the user copies a client configuration
- **THEN** it contains the port in use and the settings say that it contains a credential

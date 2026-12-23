## ADDED Requirements

### Requirement: Remembered control ports and client configuration

The desktop SHALL remember the preferred OSC and MCP ports and let the user copy an MCP client configuration while the server runs.

#### Scenario: Reopen the application

- **WHEN** a user changes a preferred port and reopens the application
- **THEN** the port is kept, MCP is not running and no credential was saved

#### Scenario: Copy a configuration

- **WHEN** the server listens and the user copies a client configuration
- **THEN** it contains the port in use and the settings say that it contains a credential

### Requirement: OSC setting

The desktop SHALL offer an OSC setting that is off by default, applies to the whole application and starts OSC with the application while it is on.

#### Scenario: First start

- **WHEN** a user never changed the setting
- **THEN** no OSC socket is open

#### Scenario: Turned on

- **WHEN** a user turns the setting on and restarts the application
- **THEN** OSC listens without another action and the settings say that devices on the network can control playback

#### Scenario: Port not available at start

- **WHEN** the OSC port cannot be opened
- **THEN** the application starts normally and the settings show the error

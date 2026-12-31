## ADDED Requirements

### Requirement: Remembered control ports and client configuration

The desktop SHALL remember the preferred OSC and MCP ports and let the user copy an MCP client configuration while the server runs.

#### Scenario: Reopen the application

- **WHEN** a user changes a preferred port and reopens the application
- **THEN** the port is kept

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

- **WHEN** the preferred OSC port is taken
- **THEN** the application starts normally, OSC uses the next free port and the settings show the port that senders must use

#### Scenario: No port available

- **WHEN** no OSC port can be opened
- **THEN** the application starts normally and the settings show the error

### Requirement: MCP setting

The desktop SHALL offer an MCP setting that is off by default and starts MCP with the application while it is on, on the loopback address only.

#### Scenario: First start with MCP unset

- **WHEN** a user never changed the setting
- **THEN** no MCP socket is open

#### Scenario: MCP turned on

- **WHEN** a user turns the setting on and restarts the application
- **THEN** MCP listens without another action and answers for the active project

### Requirement: Saved MCP access key

The desktop SHALL keep the MCP access key in the operating system's credential store and MUST NOT write it to the settings file, a project, a log or a plain file.

#### Scenario: Restart with a configured client

- **WHEN** a user copied a client configuration and restarts the application with MCP on
- **THEN** the client connects with the same key

#### Scenario: No credential store

- **WHEN** the system has no credential store
- **THEN** the key lasts for the session only and the settings say so

#### Scenario: Locked credential store

- **WHEN** the settings record a saved key and it cannot be read
- **THEN** MCP stays stopped, the key is not replaced and the settings offer Retry and Rotate

#### Scenario: Rotate

- **WHEN** a user rotates the key
- **THEN** requests with the old key are refused at once and after a restart

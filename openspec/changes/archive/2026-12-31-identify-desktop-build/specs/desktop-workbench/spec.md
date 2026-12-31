## ADDED Requirements

### Requirement: Desktop build identification

Blue SHALL show a short Git hash in About Blue and write one matching startup diagnostic to standard error on ordinary desktop launch. It SHALL include the application name, version, revision, build mode, platform and architecture. It SHALL use information embedded at build time and remain usable when no revision can be determined.

#### Scenario: Running a built application

- **WHEN** a user launches a build from a Git checkout outside that checkout and opens About Blue
- **THEN** the terminal and About identify the same source commit even if the checkout has changed
- **AND** opening other windows emits no extra startup line

#### Scenario: Missing revision

- **WHEN** the build has no usable Git revision
- **THEN** the app reports an unknown revision and starts normally

#### Scenario: Helper invocation

- **WHEN** the executable handles a package probe, worker or diagnostic invocation
- **THEN** the startup line does not change its output protocol

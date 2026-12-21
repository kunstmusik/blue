## ADDED Requirements

### Requirement: Read-only Score layer inspection

Blue SHALL expose bounded paginated metadata for committed direct objects of a requested layer via the existing authenticated MCP service.

#### Scenario: Inspect

- **WHEN** a client selects a valid layer and beat window
- **THEN** the response orders objects by time then authored order and excludes code bodies

#### Scenario: Invalid locator

- **WHEN** the layer cannot be resolved
- **THEN** no other layer is substituted

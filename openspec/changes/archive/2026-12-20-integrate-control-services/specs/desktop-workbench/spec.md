## ADDED Requirements

### Requirement: Local control services

The desktop SHALL offer opt-in local OSC controls and a read-only authenticated MCP project summary with explicit status and shutdown.

#### Scenario: Local control

- **WHEN** the user enables OSC and sends a supported message
- **THEN** the selected project routes the command through its normal transport handlers, respecting active dialogs and unavailable actions

#### Scenario: Read-only summary

- **WHEN** a local MCP client supplies the current credential and requests a summary
- **THEN** it receives committed project information or a diagnostic, with no evaluation or mutation

#### Scenario: Stop and rebind

- **WHEN** the user stops a service or changes its binding
- **THEN** queued work for the old listener cannot complete against a new project or service

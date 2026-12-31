## ADDED Requirements

### Requirement: Responsive local MCP service

Blue SHALL bound simultaneous local MCP work and allow an independent request to progress past one stalled client.

#### Scenario: Progress

- **WHEN** one client stalls in a partial request
- **THEN** a second valid ping can finish before the first client releases its connection

#### Scenario: Teardown

- **WHEN** the listener stops with partial requests
- **THEN** all workers retire and pending requests cannot retarget a new project

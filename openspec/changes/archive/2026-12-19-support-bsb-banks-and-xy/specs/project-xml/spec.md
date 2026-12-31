## ADDED Requirements

### Requirement: Multi-value BlueSynthBuilder widgets

Rust SHALL retain horizontal and vertical slider banks and XY controllers in the shared interface, using Electron-compatible canonical XML.

#### Scenario: Save and reload a bank

- **WHEN** a supported nested bank or controller is loaded and saved
- **THEN** canonical reload preserves its member order and values, authored ranges and supported widget metadata

#### Scenario: Invalid member

- **WHEN** a child has an unsupported shape
- **THEN** the reader reports the invalid content before publishing the document

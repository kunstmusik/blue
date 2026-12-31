## ADDED Requirements

### Requirement: Windows offline progress delivery

The desktop SHALL read offline Windows progress independently of the slower diagnostic polling interval while preserving cancellable reader shutdown.

#### Scenario: Engine closes after reporting

- **WHEN** a Windows offline child writes progress and closes stdout
- **THEN** the reader forwards the final complete report before retiring normally

#### Scenario: Inherited writer

- **WHEN** the process owner cancels the reader while a writer remains open
- **THEN** the reader exits without requiring another report or end of file, including when more bytes are available

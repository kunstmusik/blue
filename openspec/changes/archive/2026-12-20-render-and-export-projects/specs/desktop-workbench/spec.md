## ADDED Requirements

### Requirement: Render to Disk and CSD export

The desktop SHALL export the disk profile CSD or render supported projects to verified WAV output.

#### Scenario: Successful rendering

- **WHEN** a valid render finishes
- **THEN** the chosen new file contains verified audio and the project stays unchanged

#### Scenario: Failure or cancellation

- **WHEN** the render is cancelled or a conflicting destination appears
- **THEN** an existing file survives and private staging is cleaned up

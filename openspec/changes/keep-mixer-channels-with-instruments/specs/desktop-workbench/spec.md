## ADDED Requirements

### Requirement: Mixer strips follow the Orchestra

The Mixer SHALL show a strip for each instrument as soon as the instrument is added, and remove the strip with the instrument.

#### Scenario: First instrument of a new project

- **WHEN** a user adds an instrument to a new project
- **THEN** the Mixer shows a strip for it that is routed to Master

### Requirement: Empty effect window size

An effect without controls SHALL open in a small window. An effect with controls SHALL open at the size of its controls.

#### Scenario: New effect

- **WHEN** a user adds a new effect and opens it
- **THEN** its window has the small default size and can be resized

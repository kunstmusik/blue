## ADDED Requirements

### Requirement: Clip launch with general instruments and mixers

Generation SHALL compile a Clips graph with several instruments, BlueX7, UDOs, function tables, effects, Sends and buses.

#### Scenario: Different instruments

- **WHEN** two Tracks with different instruments and a shared effect bus launch clips
- **THEN** each clip plays its own Track's instrument through the project mixer

#### Scenario: Unsupported part

- **WHEN** the graph contains material that cannot be launched
- **THEN** the launch is refused before any sound with a message that names it, and Score playback stays available

### Requirement: Clip contents from generated sound objects

Generation SHALL prepare clips from sound objects that produce numeric notes, including their note processors.

#### Scenario: Processed clip

- **WHEN** a PatternObject clip has a transposing note processor
- **THEN** the launched notes match Electron

#### Scenario: Script clip without permission

- **WHEN** a clip contains a script and its runtime was not allowed for the project
- **THEN** the launch is refused before any script starts

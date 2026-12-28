## ADDED Requirements

### Requirement: Qualify a privately staged Mixer sample reader

The native qualification SHALL distinguish sample content and retirement in the captured output of a running stereo Mixer before claiming support for a live file reader.

#### Scenario: Install different test recordings in succession

- **WHEN** a test-owned mono recording is used in a live Master Pre processor, that processor is removed, and a different recording is installed
- **THEN** captured left audio identifies each intended recording and returns to dry after retirement
- **AND** the right lane retains its original signal
- **AND** the test owns and removes its files without using project media or opening a physical device

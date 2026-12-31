## ADDED Requirements

### Requirement: Reversible Score display settings

The project SHALL validate the two ruler formats, secondary visibility and an atomic SMPTE rate and counting mode before changing the display. Only 29.97 and 59.94 SHALL allow drop-frame counting.

#### Scenario: Change display without retiming

- **WHEN** a project switches from 24 fps to 29.97 fps drop-frame
- **THEN** both XML rate fields and the drop-frame flag agree through undo, redo and canonical reload
- **AND** object, marker, automation and media timing and generated CSD stay unchanged

#### Scenario: Reject a malformed pair

- **WHEN** a caller requests 25 fps drop-frame
- **THEN** the document, revision and history remain unchanged

#### Scenario: Keep a typed marker in the selected frame

- **WHEN** a composer enters `00:00:00:02` at 24 fps and saves and reopens the project
- **THEN** the TIME marker at 84 ms still displays frame 02
- **AND** ordinary marker drags and previously stored times keep their existing interpretation

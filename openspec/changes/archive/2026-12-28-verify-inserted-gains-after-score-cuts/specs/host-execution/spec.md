## ADDED Requirements

### Requirement: Preserve the original Score offset when inserting an automated effect

When an eligible automated gain joins ordinary playback after a nonzero Score start, the host SHALL evaluate it on the same Score pass as the sounding voice.

#### Scenario: An insertion follows a cut inside the authored slope

- **WHEN** a composer starts partway through a segment and later pastes a compatible automated gain
- **THEN** the gain follows the authored time at adoption through the next point on both channels
- **AND** restoring the line after manual control resumes the elapsed curve
- **AND** a changed start or foreign pass cannot silently retarget that writer

## ADDED Requirements

### Requirement: Windows managed recording cleanup

The host SHALL remove only the pinned recording during private Windows engine cleanup and respect sharing restrictions.

#### Scenario: Stale recording name

- **WHEN** a different file occupies a registered recording path at cleanup
- **THEN** the replacement survives

#### Scenario: Reader prevents removal

- **WHEN** a reader denies delete sharing
- **THEN** cleanup leaves the recording intact and a subsequent verified removal can succeed after the reader closes

## ADDED Requirements

### Requirement: Insert effects on a shared Mixer route

For a qualified empty stereo rack on a shared launcher Blue SHALL admit supported new inserts only when the running processor layout can implement them. It SHALL retain the same pass, source ordering and transport ownership during confirmed edits and preserve the last healthy route on refusal.

#### Scenario: Insert across a Send

- **WHEN** an eligible stereo gain is inserted, moved across a Send, bypassed and removed through history
- **THEN** each channel follows the confirmed processor placement while the held source and parallel path continue

#### Scenario: Unqualified processor

- **WHEN** a processor needs unavailable dependencies or the engine lacks the required feature
- **THEN** the change stays authored and the running graph remains available for a supported correction or explicit restart

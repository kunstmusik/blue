## ADDED Requirements

### Requirement: Preserve musical durations in mixed meters

A meter replacement SHALL encode musical durations and repeat spans of arranged Score placements in their authored base using the onset meter when that representation preserves the original span. If the initial meter is needed to recover the same span, its encoding SHALL take priority over the previous spelling. An edit that cannot represent the original beat values SHALL fail atomically.

#### Scenario: A three-beat duration starts after a meter change

- **WHEN** a three-beat BBT duration at beat 3.75 is moved from a 4/4 map into 3/4 with 7/8 at bar two by replacing meters
- **THEN** the saved duration is one bar and zero additional beats and undo restores the authored fields
- **AND** with 4/4 instead at bar two the exact three-beat onset encoding is kept

#### Scenario: A repeat would need half a tick

- **WHEN** a repeat ending on an odd eighth-note tick cannot be represented on the destination quarter-note clock
- **THEN** the original map, coordinates, identities and available redo remain intact

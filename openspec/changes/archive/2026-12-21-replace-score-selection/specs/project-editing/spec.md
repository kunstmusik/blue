## ADDED Requirements

### Requirement: SoundObject clipboard replacement and grouped paste

Blue SHALL support replacement from a single SoundObject in the clipboard and paste multiple compatible entries as one PolyObject.

#### Scenario: Single buffer entry

- **WHEN** one entry replaces several valid targets
- **THEN** all destinations retain their timing with independent replacement branches in one undo step

#### Scenario: Grouped paste

- **WHEN** the source rows have a gap
- **THEN** the pasted group preserves that gap and relative starts

#### Scenario: Invalid payload

- **WHEN** the destination does not accept the content or an identity reference cannot be resolved
- **THEN** no existing object is removed

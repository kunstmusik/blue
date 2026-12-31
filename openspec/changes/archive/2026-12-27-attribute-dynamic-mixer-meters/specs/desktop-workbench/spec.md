## ADDED Requirements

### Requirement: Show meters for acknowledged Subchannels added during playback

Mixer meters SHALL reflect measured output against the effective full-scale signal. A retired owner SHALL lose its current level and peak hold on removal or replacement.

#### Scenario: Keep unaffected meters

- **WHEN** an admitted Subchannel changes level and another is added or removed
- **THEN** original channel holds are retained and cleared only by the normal clear action or retirement
- **AND** new Subchannel results use only their own measured samples

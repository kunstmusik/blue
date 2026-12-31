## ADDED Requirements

### Requirement: Move a direct stereo low-pass in the ordered Mixer

An eligible ordinary stereo Score pass with live preparation SHALL process an unbound two-line butterlp insert using the respective input and positive literal cutoff below Nyquist for each channel. Both filter memories SHALL travel with the confirmed processor when its position changes.

#### Scenario: Move, remove and restore a live filter

- **WHEN** the user moves an admitted stereo filter, removes it and undoes removal
- **THEN** movement keeps both histories, retirement follows the ordered fade and restoration starts fresh state on the original pass

#### Scenario: Reject an unqualified lane or unavailable preparation

- **WHEN** either call is unsupported or the pass lacks compatible preparation
- **THEN** no partial installation occurs and the previous mix continues

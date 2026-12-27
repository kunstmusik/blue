## ADDED Requirements

### Requirement: Hear shared Mixer automation during Clip playback

An admitted shared playback session SHALL apply eligible new Mixer lane edits on the Score transport and restore manual control only after a confirmed handback. A stale or unsupported change SHALL preserve prior audio with a notice.

#### Scenario: Assign during a Clip

- **WHEN** a new route control is automated, edited, undone and released during shared playback
- **THEN** the original audio session stays active, the curve follows the Score clock and the prior Clip continues

#### Scenario: Changed run or refused edit

- **WHEN** a newer playback owner takes over or a lane cannot be confirmed
- **THEN** a previous receipt cannot redirect the current control or publish a deferred level

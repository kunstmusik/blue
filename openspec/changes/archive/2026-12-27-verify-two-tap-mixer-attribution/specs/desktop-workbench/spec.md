## ADDED Requirements

### Requirement: Two-tap control and meter attribution

Blue SHALL keep stereo Mixer controls and meters attached to their original strip identities when processing order differs from strip order.

#### Scenario: Trim and reroute a source with Pre and Post Sends

- **WHEN** a routed Score previews and cancels a source level, commits another, mutes, restores via history and changes output
- **THEN** the Pre Send remains independent of level, the direct and Post levels follow the source and mute closes all outgoing paths
- **AND** the original Master and return meter identities report the resulting signals without a new pass or a stale preview write

#### Scenario: Pan a return processed before or after its visible neighbor

- **WHEN** an ordinary stereo Score with fixed routes changes a return's pan mode, law, boost, mute and level
- **THEN** the correct compiled panner responds while the direct source stays unchanged and both stereo Master lanes agree with the corresponding metered mix

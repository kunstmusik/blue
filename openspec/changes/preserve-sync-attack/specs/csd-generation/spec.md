## ADDED Requirements

### Requirement: Preserve the selected attack of a Sync AudioClip

The generated Sync reader SHALL retain a native-pitch attack at the selected source start, blend into pitch-preserving stretch within a bounded window and respect authored fades and pass-relative time in ordinary playback. Eligible prepared readers SHALL use the same attack at a pass start. Prepared playback still excludes fades and mid-pass Sync entry.

#### Scenario: First selected frame

- **WHEN** the selected excerpt starts with an isolated stereo attack without an authored fade
- **THEN** playback starts with the selected per-channel values and does not repeat the attack at the opposite end

#### Scenario: Entry within a pass

- **WHEN** ordinary playback starts partway through a Sync pass
- **THEN** the attack blend and authored fades follow elapsed pass time without restarting the initial attack

#### Scenario: Full Re-Pitch tail

- **WHEN** a Re-Pitch pass has no authored fade
- **THEN** it retains linear source playback through its last output frame without an automatic silent block

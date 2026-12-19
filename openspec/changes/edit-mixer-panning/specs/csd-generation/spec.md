## ADDED Requirements

### Requirement: Media-aware mixer panning

Playback and disk generation SHALL follow the TypeScript reference for resolved track layout and panning, including application of law and off-center boost to eligible signals.

#### Scenario: Track to mixer routing

- **WHEN** a supported linked Track with a simple mono or stereo clip plays with Mixer enabled
- **THEN** the signal enters its assigned source strip once and follows the strip’s processing and gates. It cannot also bypass Mixer through a direct output

#### Scenario: Verified mono

- **WHEN** a linked track contains only confirmed mono clips and has no stereo-generating effects
- **THEN** its mono signal uses the mono panner exactly once. A mixed, stereo or unclassified layout cannot take this path

#### Scenario: Channel separation

- **WHEN** an isolated stereo side is rendered at full and zero width and with crossed Dual Pan positions
- **THEN** the per-output gain and placement follow the reference. Balance ignores the project pan law and a mono output receives no stereo law

#### Scenario: No implicit media access

- **WHEN** a portable caller supplies no usable media metadata
- **THEN** the portable model performs no I/O and cannot infer mono from a filename. Existing host requirements and missing-file diagnostics remain intact

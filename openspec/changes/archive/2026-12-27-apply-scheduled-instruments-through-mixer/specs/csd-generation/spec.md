## ADDED Requirements

### Requirement: Keep a scheduled source on its compiled Mixer strip

A qualified scheduled GenericInstrument with a direct stereo strip to Master SHALL preserve its assignment, physical output route and live writer during an explicit source revision. It SHALL keep ordinary compilation and other live profiles independent.

#### Scenario: Replace future attacks without replacing the strip

- **WHEN** a supported body changes while a voice is held
- **THEN** the Mixer runs after every voice in the private bank and only future attacks take the revision
- **AND** the live writer continues to own its route, faders and gates

#### Scenario: Refuse an ambiguous writer

- **WHEN** an identity, destination, layout or dependency cannot be matched to the startup writer
- **THEN** the update is unavailable without redirecting a held voice

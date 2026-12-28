## ADDED Requirements

### Requirement: Keep shared performance gestures on the confirmed Mixer

Eligible shared performance gestures SHALL follow the current Mixer and release their own voices without retriggering or disabling other sources.

#### Scenario: Live and preview gestures

- **WHEN** a user triggers a supported live scene or holds a supported preview during shared playback and changes routing
- **THEN** the performance retains its identity and the requested signals follow the confirmed path

#### Scenario: Release and disconnect

- **WHEN** an input disconnects or a gesture ends while other sources are active
- **THEN** the owned voice retires and the remaining sources follow the correct Track, solo and Master gates

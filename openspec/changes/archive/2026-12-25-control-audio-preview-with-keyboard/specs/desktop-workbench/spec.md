## ADDED Requirements

### Requirement: Focused media preview keyboard controls

Blue SHALL provide keyboard access to audio file preview without changing the independent project performance or capturing text field input.

#### Scenario: Reveal player

- **WHEN** F6 reaches the application
- **THEN** the Audio File Player is revealed without creating a second instance

#### Scenario: Seek and stop

- **WHEN** the waveform owns focus and the user seeks or presses Escape
- **THEN** only local preview is affected and position stays within the recording

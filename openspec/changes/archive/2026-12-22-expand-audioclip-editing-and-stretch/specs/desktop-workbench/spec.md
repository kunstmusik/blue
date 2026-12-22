## ADDED Requirements

### Requirement: AudioClip waveform fade handles, overlays, and slip drag

The lower AudioClip waveform editor SHALL display fade-in and fade-out overlays and top-band drag handles respecting clip polarity and speed scaling, plus an interior passage slip drag, all committing through project history on release.

#### Scenario: Fade-in and fade-out drag with clamping and reverse polarity

- **WHEN** a composer drags a fade handle inside the top 16 px band of a bounded AudioClip waveform
- **THEN** the preview updates smoothly, clamps against `fade_duration - other_fade`, respects `reverse` edge polarity and `outputSecondsPerSourceSecond`, cancels on `Escape` or focus loss, and commits one undoable `AudioClipEdit::FadeIn` or `FadeOut` on release

#### Scenario: Passage slip drag preserves excerpt duration

- **WHEN** a composer drags the interior of a bounded AudioClip passage strictly inside the source edge handles
- **THEN** the excerpt translates across the recording in sample-frame steps preserving `end - start`, clamps to `0..=duration`, cancels on `Escape`, and commits one undoable `AudioClipEdit::SetSourceRange` on release

#### Scenario: Source edge trim handles remain accessible below the fade strip

- **WHEN** a composer drags the left or right passage boundary below the top 16 px fade strip
- **THEN** the existing sample-frame-aligned `In` and `Out` trim handles operate unchanged

### Requirement: AudioFile copy-on-import with collision handling

When `copyToMediaFileOnImport` is enabled on a saved project with an authorized audio root, browsing for an `AudioFile` SoundObject SHALL copy the selected WAV into the project media folder, reuse identical files, suffix colliding names, and clean up cancelled or rejected staging.

#### Scenario: Copy, reuse, collision suffix, and cancel safety

- **WHEN** a composer browses an external WAV for an `AudioFile` SoundObject with `copyToMediaFileOnImport` enabled
- **THEN** the first import copies the WAV and stores a relative path, a duplicate-byte import reuses the existing file, a different-byte collision allocates a suffixed filename (`-001.wav`), and a stale/cancelled browse or failed commit leaves no stray temp or unadopted file

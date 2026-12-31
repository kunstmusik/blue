# Proposal: AudioClip waveform fade/slip handles, AudioFile copy-on-import, and multi-Track prepared playback

## Why

Composers editing Track audio still lack fade-in/fade-out overlays, fade drag handles, and passage slip dragging in the lower AudioClip waveform editor. `AudioFile` SoundObjects reject browsing when `copyToMediaFileOnImport` is enabled instead of reusing the project's safe copy-on-import flow. Scheduled prepared Track playback is also restricted to a single audio-only Track layer, forcing multi-Track audio projects back to ordinary playback.

## What Changes

- **AudioClip waveform fade overlays, fade handles, and passage slip drag** in `apps/blue-gpui/src/workbench/sound_object_editor/track_clip/waveform{,/edges}.rs`, matching Electron's `AudioClipWaveformEditor.tsx` coordinate mapping (including `reverse` fade polarity and `outputSecondsPerSourceSecond`).
- **`AudioFile` copy-on-import and collision handling** in `apps/blue-gpui/src/workbench/score_panel/sound_object.rs`, widening and reusing `timeline::audio::import::PreparedCopy` when `ProjectProperties.copy_to_media` is enabled.
- **Multi-Track prepared scheduled media** in `blue-data` (`scheduled_track.rs`, `bindings.rs`, `track_media.rs`) supporting multiple audio-only Tracks across one or more `Group::Tracks` with independent dry mixer channels, per-Track mono classification, and per-Track reader targets, plus regression coverage for constant-tempo synced/repitch regions inside multi-tempo projects.

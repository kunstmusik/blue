# Design: AudioClip waveform fade/slip handles, AudioFile copy-on-import, and multi-Track prepared playback

## Electron UI reference

Baseline source: `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/AudioClipWaveformEditor.tsx` and `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/FileBackedScoreObjectEditor.tsx` at `1b733fb30` (dark macOS 2× captures recorded in `openspec/specs/desktop-workbench/evidence.md:1291` at 1200×768 / 100% and 900×650 / 120%).

- Fade overlay band: top 16 px (`FADE_OVERLAY_HEIGHT = 16`), translucent fade-in/fade-out wedges with diagonal curve outlines and distinct top-corner drag handles.
- When `reverse` is `true`, fade-in anchors at the visual right edge and grows left; fade-out anchors at the visual left edge and grows right.
- Fade drag deltas scale by `outputSecondsPerSourceSecond` (`fade_duration / (source.end - source.start)`) and clamp against `fade_duration - other_fade`.
- Slip drag translates `source.start..source.end` along the recording while preserving exact excerpt frame length, clamped to `0..=duration`.
- Intended difference: GPUI keeps sample-frame quantization on edge trim and slip gestures, preserves existing center-y source edge trim hit tests, and uses existing GPUI `Button`/palette styling without adding a separate context-menu fade-type picker in this change.

## Constitution and license review

All changes are original Rust implementations within the existing GPL-3.0-or-later repository scope (`blue-data`, `blue-host`, and `apps/blue-gpui`). No new runtime, build, or packaging dependencies, third-party code, or bundled assets are introduced. `AudioFile` copy-on-import reuses the existing host-authorized `PreparedCopy` boundary (atomic staging, identical-byte reuse, `-001` collision suffixing, no-clobber publication, and automatic cleanup on drop/cancel). All edits route through revision-bound `ProjectHistory`.

## Technical design

### 1. Waveform fade overlays, fade handles, and slip drag

- Extend `edges::Plot` with `fade_in`, `fade_out`, `fade_duration`, and `reverse`.
- Replace `Edge { In, Out }` with `Handle { In, Out, Slip, FadeIn, FadeOut }`.
- Hit-test priority preserves existing center-y edge trim behavior:
  1. Top `unit(16.)` band checks `FadeIn` / `FadeOut` within `unit(7.)` horizontal slop (when `fade_duration > 0.`).
  2. Full height checks `In` / `Out` within `unit(7.)` horizontal slop.
  3. Passage interior strictly between `x(source.start) + slop` and `x(source.end) - slop` (when `source.end - source.start < duration`) activates `Slip`.
- `Preview { source: Range<f64>, fade_in: f64, fade_out: f64 }` renders live drag previews without mutating the document until pointer release. `Escape`, blur, window deactivation, non-left button move, pending drafts, or revision/selection changes cancel cleanly.
- `waveform.rs` paints translucent fade-in/fade-out triangles with diagonal outlines and distinct rounded-square fade knobs inside the top strip.

### 2. `AudioFile` copy-on-import

- Widen `timeline::audio::import::PreparedCopy` (`stage`, `adopt`) from `pub(super)` to `pub(in crate::workbench)`.
- In `score_panel/sound_object.rs`, extend `Browse` with `copy_folder: Option<String>` and `token: Arc<AtomicBool>`. Cancel prior in-flight tokens when starting a new browse.
- Remove the `copy_to_media` rejection and stage through `PreparedCopy::stage` when `project_file.is_some() && copy_to_media`.
- Recheck `copy_to_media`, `media_folder`, `audio_root`, `project_file`, and `!token` in `browse_current`. On completion, call `copy.adopt(|media, _| ...)` to publish atomically (or reuse identical bytes / suffix collisions) and roll back the published file if project command application fails.

### 3. Multi-Track prepared scheduled media & constant-tempo regions

- Replace `Score::scheduled_track` with `Score::scheduled_tracks`, accepting one or more `Group::Tracks` layers (1–64 total clips across up to 64 Tracks) with no SoundObjects, instruments, processors, or automation, allowing empty auxiliary Track layers.
- Add `qualify_dry_mixer_tracks` in `scheduled/bindings.rs` verifying every active Track resolves to a distinct mixer source strip, every `mixer.sources` strip routes directly to `Master` with empty chains, `mixer.subs` is empty, `mixer.extra == 0.`, and all controls are unique, finite, in-bounds, and un-automated.
- Update `track_media.rs` to key reader `targets` by `(track_id, channels, excerpt)`, assign monotonic `source_order` across all emitted events, and compute `mono_tracks` per-Track (including the per-Track partial-out-of-window mono rejection).
- Keep synced/repitch crossing-tempo rejection intact per Electron's `getConstantTempo`, and add tests confirming synced/repitch clips strictly inside constant-tempo segments of multi-tempo projects compile cleanly.

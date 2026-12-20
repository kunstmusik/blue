## Context

Fit a finite Track recording to a musical duration and choose whether its pitch follows playback speed.

## Goals / Non-Goals

Offer Fit to Beats on finite excerpts and switch between Original, Sync and Re-Pitch with stable history and XML reload. Check real rendered duration, pitch, excerpt edges, table allocation and playback from inside a clip. Preserve release defaults and unrelated editors.

## Electron UI reference

Compared `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/AudioClipScoreObjectEditor.tsx` at `65f270dba`. Captured the specified Score study on macOS, dark theme at 2×, 1200×768 at 100% and 900×650 at 120% zoom. Use rust/fixtures/scheduled-track-media.blue with a four-second clip and a local five-second modulated stereo sine WAV. Compare the TrackLayerGroupCanvas Fit to Beats action, the original excerpt, speed controls and waveform. GPUI uses a focused beat dialog and contextual speed choices pending the full lower editor.

## Decisions

Keep source bounds, BPM calibration and requested mode on the clip through typed history. Use checked, bounded Csound tables for constant-tempo playback. Reject unsupported clock or source layouts explicitly. Keep waveform reads in source coordinates.

## Risks / Trade-offs

Delayed work must not outlive its owner. Exercise failure, replacement and cancellation with deterministic fixtures and distinguish physical or external checks.

## Constitution and license review

Original Rust in the existing component license scopes. No new dependencies, Node launches, services or packaged JavaScript. Compare the maintained Electron sources and retain component notices. Keep host operations outside the portable model and apply durable project edits through history.

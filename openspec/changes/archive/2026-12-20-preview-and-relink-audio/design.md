## Context

Show where sound is present in each recording and repair missing references without changing clip timing.

## Goals / Non-Goals

Display bounded waveforms with source offsets, looping and explicit missing or sampled status. Relink one clip using a verified source and test cancellation, undo, redo and reopen. Preserve release defaults and unrelated editors.

## Electron UI reference

Compared `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/AudioClipWaveformEditor.tsx` at `65f270dba`. Captured the specified Score study on macOS, dark theme at 2×, 1200×768 at 100% and 900×650 at 120% zoom. Use rust/fixtures/scheduled-track-media.blue with a four-second clip and a local five-second modulated stereo sine WAV. Compare Score clip peaks, file visibility, repair and hover behavior. The first GPUI workflow uses the clip context menu.

## Decisions

Decode bounded authorized WAV peaks off the UI thread, keep previews separate from saved data and invalidate superseded work. Bind each picker to its own placement, project, revision and frame.

## Risks / Trade-offs

Delayed work must not outlive its owner. Exercise failure, replacement and cancellation with deterministic fixtures and distinguish physical or external checks.

## Constitution and license review

Original Rust in the existing component license scopes. No new dependencies, Node launches, services or packaged JavaScript. Compare the maintained Electron sources and retain component notices. Keep host operations outside the portable model and apply durable project edits through history.

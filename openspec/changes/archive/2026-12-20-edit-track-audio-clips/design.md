## Context

Compose directly with WAV recordings on the Score.

## Goals / Non-Goals

Add a verified WAV to an empty Track location, reposition it on that Track and expose trim and fade handles. Exercise undo, redo, XML reload, cancellation, tempo and clipped playback. Preserve release defaults and unrelated editors.

## Electron UI reference

Compared `packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/ScoreTimeCanvasContextMenus.tsx` at `65f270dba`. Captured the specified Score study on macOS, dark theme at 2×, 1200×768 at 100% and 900×650 at 120% zoom. Use rust/fixtures/scheduled-track-media.blue with a four-second clip and a local five-second modulated stereo sine WAV. Compare the clip editor, Track waveform, source trim and fades at both sizes.

## Decisions

Use reversible typed operations for clip creation, placement, trims and fades. Bind previews to the captured project, Track and displayed time axis. Preserve the source file and refuse edits with unsupported clocks or an invalid fade envelope.

## Risks / Trade-offs

Delayed work must not outlive its owner. Exercise failure, replacement and cancellation with deterministic fixtures and distinguish physical or external checks.

## Constitution and license review

Original Rust in the existing component license scopes. No new dependencies, Node launches, services or packaged JavaScript. Compare the maintained Electron sources and retain component notices. Keep host operations outside the portable model and apply durable project edits through history.

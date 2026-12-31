## Context

Produce a disk CSD or verified audio file from an immutable project snapshot.

## Goals / Non-Goals

Offer disk CSD export and WAV rendering. Verify no-clobber, close and cancellation. Check cumulative authoring, undo, reload and playback. Measure real disk audio against expected notes, duration, channel count and silence. Preserve release defaults and unrelated editors.

## Electron UI reference

Compared `packages/blue-app/src/main/application-menu.ts` at `839d3a2d4`. Captured the shared launcher study on macOS, dark theme at 2×, 1200×768 at 100% and 900×650 at 120% zoom. File offers Render to Disk. Project offers CSD export. Compare main/csd-export.ts and the disk render workflow.

## Decisions

Use the existing native Blue Engine and a dedicated worker for managed PCM WAV. Enforce output ownership at publication, keep runtime settings and cancellation separate from project history, and retain output diagnostics.

## Risks / Trade-offs

Delayed work must not outlive its owner. Exercise failure, replacement and cancellation with deterministic fixtures and distinguish physical or external checks.

## Constitution and license review

Original Rust in the existing component license scopes. No new dependencies, Node launches, services or packaged JavaScript. Compare the maintained Electron sources and retain component notices. Keep host operations outside the portable model and apply durable project edits through history.

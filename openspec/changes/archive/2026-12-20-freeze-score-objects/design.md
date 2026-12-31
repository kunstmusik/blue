## Context

Render a selected placement to project-local audio while keeping the exact authored object recoverable.

## Goals / Non-Goals

Select a supported Score object, freeze it to a new project-local WAV and play the retained wrapper. Verify references, XML reload, time mapping, cancellation, history, unsupported inputs and stale publication. Preserve release defaults and unrelated editors.

## Electron UI reference

Compared `packages/blue-app/src/main/freeze-score-objects.ts` at `65f270dba`. Captured the specified Score study on macOS, dark theme at 2×, 1200×768 at 100% and 900×650 at 120% zoom. The Score object context menu in ScoreTimeCanvasContextMenus.tsx offers Freeze/Unfreeze ScoreObjects. Use rust/fixtures/sine.blue and compare single-object states.

## Decisions

Use the managed offline worker, explicit project audio root and one reversible typed operation. Restrict initial rendering to supported single top-level placements and leave audio intact on undo. No implicit global processing or media access.

## Risks / Trade-offs

Delayed work must not outlive its owner. Exercise failure, replacement and cancellation with deterministic fixtures and distinguish physical or external checks.

## Constitution and license review

Original Rust in the existing component license scopes. No new dependencies, Node launches, services or packaged JavaScript. Compare the maintained Electron sources and retain component notices. Keep host operations outside the portable model and apply durable project edits through history.

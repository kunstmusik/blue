## Context

Transform Score selections and convert eligible objects from the Score context menu.

## Goals / Non-Goals

Implement validated selection movement, alignment, order and eligible conversions as reversible operations. Expose Score context commands matching Electron, including cancellation and stale menu handling. Verify history, identities, XML reload, native and WASM operation contracts and generation. Preserve release defaults and unrelated editors.

## Electron UI reference

Compared `packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/ScoreTimeCanvasContextMenus.tsx` at `53a24fc20`. Compare on macOS, dark theme at 2×, 1200×768 at 100% and 900×650 at 120% zoom. Matched captures of two selected GenericScore phrases on one layer show Convert to PolyObject, Follow the Leader, Reverse, Align, Shift and objective duration commands in the block menu. Convert to Machine is disabled for multiple phrases.

## Decisions

Resolve stable placement keys under one document revision. Plan changes before publication, preserve interleaved media and reject ambiguous durations or unsupported placements. Preserve references and identities on undo. Keep cross-project library transfers separate.

## Risks / Trade-offs

Delayed work must not outlive its owner. Exercise failure, replacement and cancellation with deterministic fixtures and distinguish physical or external checks.

## Constitution and license review

Original Rust in the existing component license scopes. No new dependencies, Node launches, services or packaged JavaScript. Compare the maintained Electron sources and retain component notices. Keep host operations outside the portable model and apply durable project edits through history.

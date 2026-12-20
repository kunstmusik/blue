## Context

Create and edit three additional Score object kinds without changing the host execution policy.

## Goals / Non-Goals

Create each kind on eligible layers and test stable identity, order, undo, redo, save and reopen. Edit content and audio references through typed project operations. Verify native and WASM adapters and rejection cases. Match Electron controls and editor selection. Check save, cancel, failed edits and stale browse completions. Preserve release defaults and unrelated editors.

## Electron UI reference

Compared `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/FileBackedScoreObjectEditor.tsx` at `53a24fc20`. Compare on macOS, dark theme at 2×, 1200×768 at 100% and 900×650 at 120% zoom. Captures at both sizes use three adjacent objects derived from fixtures/smoke-test.blue, a disposable source.wav and a non-executing command. The Comment editor uses plain text with line numbers. ExternalScoreObjectEditor has Command Line and an editor below. AudioFile has Audio File and Csound tabs, Sound File, browse and metadata. Compare CodeBackedScoreObjectEditor and ScoreTimeCanvasContextMenus for labels and behavior.

## Decisions

Use stable placement keys, typed validated content changes and reversible structure operations. Preserve XML text, credentials-free file references and existing media authorization. Keep External content editable without launching a command. Use the shared score object panel, its draft lifecycle and project history.

## Risks / Trade-offs

Delayed work must not outlive its owner. Exercise failure, replacement and cancellation with deterministic fixtures and distinguish physical or external checks.

## Constitution and license review

Original Rust in the existing component license scopes. No new dependencies, Node launches, services or packaged JavaScript. Compare the maintained Electron sources and retain component notices. Keep host operations outside the portable model and apply durable project edits through history.

## Context

Edit script source and the retained Process on Load flag directly from a score placement. Respect the existing separation between editing and execution.

## Goals / Non-Goals

Add PythonObject and JavaScriptObject creation and expose all three script editors on selection. Preserve source and flags across undo, redo and XML reload, checking native and WASM patches. Exercise draft cancellation, save, stale target handling and the existing execution boundary. Preserve release defaults and unrelated editors.

## Electron UI reference

Compared `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/CodeBackedScoreObjectEditor.tsx` at `53a24fc20`. Compare on macOS, dark theme at 2×, 1200×768 at 100% and 900×650 at 120% zoom. The captures show adjacent Python, JavaScript and Clojure objects with a one-line score. JavaScriptObjectEditor and ClojureObjectEditor also expose Process on Load and runtime controls. Only Python and JavaScript are listed under Add SoundObject.

## Decisions

Keep source and flag in one typed edit. Editing or opening an object must never grant execution permissions or start a process. Use existing runtime policies for supported generation. Track interactive reinitialization and unavailable runtimes separately.

## Risks / Trade-offs

Delayed work must not outlive its owner. Exercise failure, replacement and cancellation with deterministic fixtures and distinguish physical or external checks.

## Constitution and license review

Original Rust in the existing component license scopes. No new dependencies, Node launches, services or packaged JavaScript. Compare the maintained Electron sources and retain component notices. Keep host operations outside the portable model and apply durable project edits through history.

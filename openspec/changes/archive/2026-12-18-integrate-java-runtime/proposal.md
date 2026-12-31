# Proposal

## Why

All 77 bundled project documents open, but 37 first require Python for generation and four first require Clojure. Musicians with trusted Java Blue projects need explicit execution in the Rust host without making Java a requirement for reading files, the portable model or the ordinary desktop build.

## What Changes

- Reuse the existing Java helper in a private child process per compilation. Preserve its existing Electron and CLI transport. Support Jython scores, Machine scripts, instruments and note processors and Clojure scores using the installed helper libraries.
- Require explicit native opt-in, validate typed responses and dispose the helper on success, failure, timeout and cancellation. Never resolve project-specified Maven dependencies automatically.
- Give GPUI an explicit playback path for opted-in projects and keep import, edits, undo, save and inventory free of script execution. Compare portable requests on native and WASM using controlled fixtures.
- Full score syntax, LineObject and TrackerObject rendering, external commands, dependency installation and redistribution of a JVM stay outside this change.

## Capabilities

### Modified Capabilities

- `host-execution` covers Java execution, note-list exchange, opt-in and lifecycle.
- `desktop-workbench` covers deliberate playback of a trusted document and cancellation of pending generation.

## Impact

Rust and GPUI remain GPL-3.0-or-later. Keep the helper separate, with its EPL-2.0 source and mixed-license assets in their original scope. Preserve Blue data MIT attribution. Add no new third-party runtime or redistributed asset. A Java installation and a rebuilt helper are required only for native Java execution.

## Why

Phase 252b addresses a project-open failure. Electron can save tempo changes tied to a bar and beat. Rust rejects even a valid bar 2 beat 1 tempo point in an otherwise readable composition. Converting it permanently to beat 4 would move it to the wrong measure after a meter edit.

## What Changes

- Retain BBT, BBST and BBF tempo positions, derive playback beats from the declared meter, and preserve the authored units through canonical saves.
- Recompute dependent points before publishing meter edits. Preserve musical positions across BPM and curve edits. Reject ambiguous edits from beat-only callers.
- Keep elapsed-time tempo positions explicitly unsupported pending separate clock semantics. Leave GPUI unit selection and snapping unchanged.

## Capabilities

### Modified Capabilities

- `project-xml` — Accept and preserve musical tempo positions in the shared project reader and writer.
- `project-editing` — Reconcile retained positions when editing tempo and meter.

## Impact

Portable project timing, operation validation, native tests and the existing TypeScript and WASM comparison harness. No public operation, desktop control, host permission or package change.

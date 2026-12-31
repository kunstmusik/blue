## Implementation

- [x] 1.1 Compare Electron chain moves and cover the missing positioned transfer with a portable regression test.
- [x] 1.2 Implement the typed move, validation, playback classification and history replay. Check exact positions, automation and embedded identities, aliases, feedback, rejected and stale operations, no-ops, Undo and Redo.
- [x] 1.3 Update JS types and compare native, Node WASM and Chromium WASM with the live TypeScript model, including saved order and generation.

- [x] 1.4 Exercise refused removal followed by a cross-strip move, subsequent bypass, live faders and independent routing. Check that the acknowledged owner stays audible and unsupported transfers wait for Play.

## Delivery

- [x] 2.1 Checks — Run focused model tests, portable verification, affected desktop checks, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm original implementation, unchanged notices, dependencies and packaging.
- [x] 2.3 Review — Independently challenge routing, binding and identity preservation, no-op handling and playback classification. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record results in `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md` and update the roadmap and parity inventory. Distinguish authored moves from live audio and desktop gesture checks.

- [x] 2.5 Visual — Compare matched Electron and GPUI captures of the chain and move chooser with the desktop slice. Only existing playback diagnostics change in this slice.

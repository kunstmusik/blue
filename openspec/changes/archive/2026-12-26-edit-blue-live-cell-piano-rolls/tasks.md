## 1. Reproduce and isolate

- [x] 1.1 Desktop owner records the running Electron baseline in design.md before UI work. Reproduce the missing note route from the real Blue Live cell surface and check its existing text and metadata alternatives.
- [x] 1.2 Model owner prepares a Blue-owned host-free two-owner fixture. Verify accepted XML, direct and unsupported kinds, distinguishable notes, duplicate names, existing timing and expected projected events.

## 2. Model and ownership

- [x] 2.1 Model owner implements owner validation, projection, note keys and typed edits at auxiliary/editing.rs. Share the 253a roll rules and test direct-only resolution, crossed owners, invalid fields, stale revisions and unchanged placed/Pattern APIs.
- [x] 2.2 Test add, group move, resize, removal, cancellation, no-op, rejection, undo/redo identities, redo after rejection, branching and canonical reload. Exercise structural operations between note edits and history replay. Verify retained size, selection and savepoint behavior.
- [x] 2.3 Bindings owner verifies public native, Node WASM and Chromium behavior against live TypeScript fixtures. Extend affected JS wrappers, declarations and negative decoding tests for any new exposed operation. Register new portable suites in tests/all.rs.

## 3. Desktop and persistence

- [x] 3.1 Desktop owner integrates blue_live/space.rs and blue_live/editor.rs with the shared editor and tests the actual command, keyboard, dock reveal, floating frame, empty roll and unaffected adjacent actions.
- [x] 3.2 Exercise cancelled gestures, focus loss, IME, competing drafts, switched targets, delayed clipboard, remount, superseded replies, one labeled project action per accepted gesture, undo to clean and failed saves. Validate reload in both applications.
- [x] 3.3 Compare explicit host-free trigger preparation before/after undo and redo using the intended cell. Exercise stale batch rejection, pending and active sessions, Stop and replay with simulated replies. Preserve active voice ownership and report unsupported runtime paths. Defer new trigger modes and session handoff to 259.

## Delivery

- [x] 4.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`. Inspect new files.
- [x] 4.2 Licensing — Confirm fixture provenance, component terms, headers and unchanged dependency and notice inventories.
- [x] 4.3 Review — Obtain independent adversarial review of ownership, replay, cancellation, stale callbacks, failure paths, licensing and the desktop Node dependency boundary. Resolve findings and repeat checks.
- [x] 4.4 Evidence — Update `openspec/specs/project-editing/evidence.md`, `openspec/specs/desktop-workbench/evidence.md`, `openspec/electron-parity.md` and `openspec/roadmap.md` with measured behavior and remaining gaps.
- [x] 4.5 Visual — Compare matched Electron and GPUI screenshots at normal and constrained sizes and zoom extremes, including detached focus and disabled states. Record deliberate differences and platform gaps.

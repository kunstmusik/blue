## 1. Reproduce and isolate

- [x] 1.1 Desktop owner records the running Electron baseline in design.md before UI work. Reproduce the missing note route from the real Project SoundObject surface and check its existing text and metadata alternatives.
- [x] 1.2 Model owner prepares a Blue-owned host-free two-owner fixture. Verify accepted XML, direct and unsupported kinds, distinguishable notes, duplicate names, existing timing and expected projected events.

## 2. Model and ownership

- [x] 2.1 Model owner implements owner validation, projection, note keys and typed edits in resource/piano_roll.rs and the desktop definition owner. Share the 253a roll rules and test direct-only resolution, crossed owners, invalid fields, stale revisions and unchanged placed/Pattern APIs.
- [x] 2.2 Test add, group move, resize, removal, cancellation, no-op, rejection, undo/redo identities, redo after rejection, branching and canonical reload. Prove scalar and note changes compose atomically, including conflicting or invalid values.
- [x] 2.3 Bindings owner verifies public native, Node WASM and Chromium behavior against live TypeScript fixtures. Extend affected JS wrappers, declarations and negative decoding tests for any new exposed operation. Register new portable suites in tests/all.rs.

## 3. Desktop and persistence

- [x] 3.1 Desktop owner integrates library_item/{definitions,draft,editor_view}.rs and project_sounds.rs with the shared editor and tests the actual command, keyboard, dock reveal, floating frame, empty roll and unaffected adjacent actions.
- [x] 3.2 Exercise cancelled gestures, focus loss, IME, competing drafts, switched targets, delayed clipboard, remount, superseded replies, local undo, dirty parking, Save All, Discard and Cancel. Validate reload in both applications.
- [x] 3.3 Compare generated events at two linked placements and one independent copy before and after Save, undo, redo and project reopen. Check the selected Instance and open definition inspector, blocked removal, an undo branch, stale baseline XML and competing text. Verify a linked Score change is held for the next Play before engine submission and healthy playback continues. Broader resource families and transfers continue in 254.

## Delivery

- [x] 4.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`. Inspect new files.
- [x] 4.2 Licensing — Confirm fixture provenance, component terms, headers and unchanged dependency and notice inventories.
- [x] 4.3 Review — Obtain independent adversarial review of ownership, replay, cancellation, stale callbacks, failure paths, licensing and the desktop Node dependency boundary. Resolve findings and repeat checks.
- [x] 4.4 Evidence — Update `openspec/specs/project-editing/evidence.md`, `openspec/specs/desktop-workbench/evidence.md`, `openspec/electron-parity.md` and `openspec/roadmap.md` with measured behavior and remaining gaps.
- [x] 4.5 Visual — Compare matched Electron and GPUI screenshots at normal and constrained sizes and zoom extremes, including detached focus and disabled states. Record deliberate differences and platform gaps.

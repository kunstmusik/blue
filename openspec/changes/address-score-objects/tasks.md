## 1. Model and boundary

- [ ] 1.1 Confirm reference behavior and license scopes. Add multiple nested GenericScore fixtures with duplicate labels and distinct content in `rust/crates/blue-data/tests`.
- [ ] 1.2 Add document-scoped target projections and reversible typed edits. Cover stale revisions, wrong documents, missing targets and history identity.
- [ ] 1.3 Expose equivalent operations through `blue-data-wasm` and `rust/js`. Test detached views, cancellation and existing first-object callers.

## 2. Desktop session

- [ ] 2.1 Connect GPUI selection and per-target draft handling to live document projections. Cover abandon, cancel, undo, redo, dirty state, external save conflict and active playback.
- [ ] 2.2 Use rem layout and a shared geometry conversion for pixel-only drawing and input. Test two baselines and document intentional fixed dimensions before Phase 6.5.
- [ ] 2.3 Verify the second object survives save and reopen on disposable copies and that playback uses the regenerated score. Record manual steps and limits.

## 3. Verify

- [ ] 3.1 Run `pnpm rust:verify`, `pnpm rust:ui:test`, GPUI formatting, Clippy and build. Validate XML and CSD before and after undo.
- [ ] 3.2 Update the editing contract, check `pnpm spec:check` and pass the sizing checks to application zoom.

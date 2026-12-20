# Tasks

## 1. Catalog and operations

- [ ] 1.1 In `rust/fixtures`, add an original host-free stereo sine with half-amplitude on the right, an assignable mixer gain and two plateau values separated by a ramp. Pin the fixed and assigned projections and disk output against live TypeScript. Keep the Python requirement of `automation1.blue` intact.
- [ ] 1.2 In `rust/crates/blue-data/src/project`, derive one inventory from the instrument, BSB, mixer and layer owners. Compare order, keys, eligibility, domain, units, decimal text, color, fixed values and curve data for the gain, nested BSB controls, two same-name effects, sends, Master, pan and linked Audio examples. Test disabled and unresolved targets separately.
- [ ] 1.3 Extend `editing/identity.rs`, `operation.rs` and the relevant owners. Test assignment, reassignment via the A menu, explicit move, remove, clear, cleanup, selection and color on root, nested and Track rows. Check first-point seeding and custom colors. Reject stale keys, duplicate identities, ineligible layers, conflicting manual writes and presets atomically.
- [ ] 1.4 Exercise submit and replay with named history, stable identities, saved state and branching. Verify assignment locks, cancellation, no-op and rejected edits preserve pending work and redo. Confirm unassignment keeps points, later destructive Mixer edits cannot silently delete them, and reassignment restores the curve.
- [ ] 1.5 Expose typed projections and each operation through `rust/crates/blue-data-wasm` and `rust/js`. Test positive and invalid calls in `types.test.ts` and runtime tests, including forged payloads, and verify documented usage without exposing trusted inverses.
- [ ] 1.6 Test the authored selected line across Rust and TypeScript using punctuation and equivalent collation keys. Reject unsafe retargeting. Include two references to one parameter, competing owner IDs and allocations beside missing, nested, library, Blue Live and unassigned Track IDs. Verify a moved linked send remains identifiable and removable outside the old scope and undo restores eligibility.
- [ ] 1.7 Compare manual values, serialized parameter values, seeded and retained points, lock state and both generated profiles for an omitted parameter set to −12 dB, assignment, reload, removal, another manual edit, reassignment and history traversal. Include an enabled line loaded with divergent manual and fixed values and a send.

## 2. Owner compatibility checkpoints

- [ ] 2.1 In `project/score.rs` and `instrument.rs`, read and write supported Track-owned instruments. Compare the historical and current representations, local UIDs, enablement, canonical save and reload, and mixed clip order. Verify independent copies and atomic rejection of malformed instruments.
- [ ] 2.2 Compare Track targeting, parameter enumeration, note instrument substitution and routing in `project/csd` with live TypeScript for enabled, disabled and missing owners. Verify the arrangement remains independent on serialization, duplication and replay.
- [ ] 2.3 In `project/blue_x7.rs` accept and reconcile supported automation with the voice and descriptor table. Compare historical voice-only and current list forms, partial and invalid payloads, standalone copies, quantization and identity preservation against the reference.
- [ ] 2.4 In `project/csd/playback.rs` and BlueX7 generation compare supported fixed, active and next-note controls, independent instances and the diagnostic for unqualified bindings. Keep the existing playback JSON compatible. Record exactly which controls the menu can enable.

## 3. Integration

- [ ] 3.1 Extend `rust/parity` with live native, Node and Chromium comparisons for ordered layers, owner bindings, XML, realtime, disk and playback results before and after edits, undo, redo and reload. Confirm all reviewed example identities and investigate any changed output.
- [ ] 3.2 Exercise desktop history through `apps/blue-gpui/src/project` with a pending draft, failed save and obsolete playback. Verify the project stays editable without Java, media or engine access.

## Delivery

- [ ] 4.1 Checks — Run focused model, adapter and desktop tests, `pnpm rust:verify`, `pnpm rust:ui:test`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Recheck the standalone source export for new fixture paths.
- [ ] 4.2 Licensing — Verify fixture authorship, MIT data attribution, local BlueX7 notices and applicable dependency inventories.
- [ ] 4.3 Review — Independently review identity collisions, unavailable versus missing owners, destructive cleanup, fixture coverage, stale callbacks and history replay. Resolve findings and rerun affected checks.
- [ ] 4.4 Evidence — Record revisions, supported forms, differences and tests in `openspec/specs/project-editing/evidence.md`, `openspec/specs/project-xml/evidence.md` and `openspec/specs/csd-generation/evidence.md`.

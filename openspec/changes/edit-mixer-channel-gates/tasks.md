# Phase 57 tasks

## 1. Channel targets and commands

- [ ] 1.1 Extend `rust/crates/blue-data/src/project/editing/identity.rs` and `project/mixer/editing.rs`. Project stable channel keys and test equal captions, separate track lists, both taps, undo/redo, a foreign document and no new XML identifiers in `tests/mixer_inserts.rs`.
- [ ] 1.2 Implement mute and solo through the channel owner. Exercise `tests/layers.rs` for Audio, Event, disabled and missing links. Test atomic rejection of Master solo and preservation of dormant flags.
- [ ] 1.3 Project exclusion and audible send state from the shared gate policy in `project/csd/orchestra/processing.rs`. Compare a soloed return, explicit mute, Master mute and dry exclusion to `project/csd/playback/gates.rs` and an offline render. Match the muted-solo four-gate case [1, 0, 0, 0] against the live TypeScript policy and verify silence separately.
- [ ] 1.4 Implement associated list rename and extra render beats. Test blank and `null` names, conflicting captions, missing association, exact restoration of different old names, zero, 0.75, negative and nonfinite inputs, and 0.375 added seconds at a constant 120 BPM.
- [ ] 1.5 Extend the named operation and projection through `rust/crates/blue-data-wasm/src/project.rs` and `rust/js/` where needed. Check declarations and JS tests against typed native failures, unknown fields, arrays and attempted inverse replay. Preserve existing wire forms.

- [ ] 1.6 In `project/mixer.rs` and post-load association validation, support explicitly empty linked Track captions. Check native, Node and Chromium load, unrelated edit, save and reload. Cover missing name, unresolved association and non-Track roles. Record the Java revision and exact loader scope.

## 2. Mixer and Score interaction

- [ ] 2.1 Wire the projection to `apps/blue-gpui/src/workbench/mixer/view.rs`, `mixer.rs` and existing timeline headers. In `workbench/mixer_test.rs` verify real gate buttons, disabled reasons, pinned Master, an Audio header edit in each direction and Event flag independence.
- [ ] 2.2 Exercise group rename, precise tail entry, blur, Enter, Escape, composition, competing drafts and an obsolete floated panel. Assert one semantic undo label per accepted change and no dirty state on cancellation.
- [ ] 2.3 Extend `rust/parity/mixer52.mjs` with linked and wet-only fixtures. Compare XML, gate metadata and actual rendered levels through save and reload. Document the controls in `apps/blue-gpui/README.md`.
- [ ] 2.4 Through project history, verify the semantic label, stable identities, dirty state, commit, save, undo, redo, branch, competing drafts, failed save, no-op and stale rejection. Check playback invalidation on accepted changes only.

## Delivery

- [ ] 3.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:test`, the locked format, build and Clippy checks with and without zoom-probe, the focused offline engine checks, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`.
- [ ] 3.2 Licensing — Verify sources, scope and notices against the design. Recheck affected inventories and packaged notices if dependencies or bundled content change.
- [ ] 3.3 Review — Independently review the integrated work against the scenarios, including failure and cancellation. Resolve findings and repeat affected checks before closing.
- [ ] 3.4 Evidence — Record results, references, differences and unresolved checks in `openspec/specs/project-editing/evidence.md`, `openspec/specs/desktop-workbench/evidence.md`, `openspec/specs/project-xml/evidence.md` and `openspec/specs/csd-generation/evidence.md`. Update the roadmap after verification.
- [ ] 3.5 Visual — Compare Electron and GPUI screenshots of the same project and interaction at 1200×768 and 100%, then 900×650 and 120%, dark at 2×. Record geometry, focus, typography, icons, colors and intentional differences, including a detached check.

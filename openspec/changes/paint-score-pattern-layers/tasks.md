## Implementation

- [ ] 1.1 Inspect the Electron sources and tests in design.md and capture the running baseline before implementation with two rows with a source each, sparse steps at indices 0, 15 and 16 and an empty row.
- [ ] 1.2 Implement bounded cell writes and length changes beside blue-data score/patterns.rs. Test duplicate writes, clears beyond capacity, overflow, stale last target, missing XML length defaulting to 4, rejection of zero, negative, fractional, malformed and overflowing lengths, canonical block trimming to exactly 16 zero bits for an empty row and generated event spacing.
- [ ] 1.3 Add the projected grid and shared playhead to workbench/timeline with drag.rs. Check dense work counts, exact boundaries at zoom, skipping, reversal, vertical drift, erase, blur, deactivation, stale release, single commit and explicit length changes.
- [ ] 1.4 Exercise public edits through project/operation.rs, rust/js/types.test.ts and native, Node WASM and Chromium comparisons with live TypeScript. Reject unknown fields, positional input and private restores.
- [ ] 1.5 Check one labeled commit, undo to clean, redo, branching, rejected and no-op edits preserving redo, stable identities, pending drafts, save failure, XML reload, CSD and playback reconciliation.
- [ ] 1.6 Verify scroll extent through paint, erase, undo, redo, length changes and reload with a far active cell, a longer sibling and an empty row. Retest header source access after replacing the bar.
- [ ] 1.7 Exercise Set Step Length… from the group spacer with empty and populated groups. Verify prefill, invalid text, zero, fractions and overflow, correction, Enter, Cancel, Escape and stale dismissal. Check unchanged history on cancellation and one undo after Apply.

## Delivery

- [ ] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm test`, `pnpm lint`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Inspect new files.
- [ ] 2.2 Licensing — Confirm original GPL work, preserved notices and unchanged distributions.
- [ ] 2.3 Review — Obtain independent adversarial review of integrated stale and failure paths, dependencies, Node launch sites and helper scope. Resolve findings and rerun checks.
- [ ] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and `openspec/specs/project-editing/evidence.md` and the parity inventory with measured results and unverified platforms.
- [ ] 2.5 Visual — Compare matched running Electron and GPUI captures at both sizes and zoom levels. Record geometry, theme, focus, disabled states, interactions and intentional differences.

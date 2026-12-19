# Phase 61 tasks

## 1. Graph and history

- [ ] 1.1 Implement shared candidate validation under `project/mixer/` and reuse the alias rule from `project/csd/orchestra/routing.rs`. Test output, send, mixed, self, bypassed and zero-amount cycles, Master restrictions, alias collisions, reverse display order and repairing one missing target among existing faults.
- [ ] 1.2 Add typed output and subchannel commands. Exercise `project/editing/identity.rs` through removal of a middle strip with mixed chains and inbound sends on both taps. Compare surviving keys across undo, redo and branching in one document. On reload compare persistent IDs and edges and reject old commands.
- [ ] 1.3 Verify preflight rejection for linked tracks, external or unresolved writers, stored BSB references, draft owners and assigned parameters including Blue Live. Add a literal writer and a widget-generated target. Include dormant unassigned curves, alias-only outputs, accidental acquisition of a missing target and cut–remove–recreate–paste with a BSB channel selection. Assert no user code is executed or rewritten.
- [ ] 1.4 Extend `rust/parity/mixer52.mjs` against the TypeScript graph and writer. Check XML, CSD, parameter IDs, gate order and offline audio after add, retarget, rename, remove, undo and reload.
- [ ] 1.5 Extend the named operation and projection through `rust/crates/blue-data-wasm/src/project.rs` and `rust/js/` where needed. Check declarations and JS tests against typed native failures, unknown fields, arrays and attempted inverse replay. Preserve existing wire forms.

## 2. Output menus and subchannel management

- [ ] 2.1 Wire proposed choices, reasons, Add Subchannel, inline rename and confirmed removal in `apps/blue-gpui/src/workbench/mixer/`. Verify exact selection, focus recovery, F2, Enter, Escape, composition and stale prompts from a detached Mixer.
- [ ] 2.2 Exercise removal with an open effect, a competing draft, surviving neighbors, fail-to-save, undo, and a new strip with the old name in `workbench/mixer_test/`. Verify no orphaned window. Document routing safeguards and remaining runtime limits.
- [ ] 2.3 Through project history, verify the semantic label, stable identities, dirty state, commit, save, undo, redo, branch, competing drafts, failed save, no-op and stale rejection. Check playback invalidation on accepted changes only.

## Delivery

- [ ] 3.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:test`, the locked format, build and Clippy checks with and without zoom-probe, the focused offline engine checks, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`.
- [ ] 3.2 Licensing — Verify sources, scope and notices against the design. Recheck affected inventories and packaged notices if dependencies or bundled content change.
- [ ] 3.3 Review — Independently review the integrated work against the scenarios, including failure and cancellation. Resolve findings and repeat affected checks before closing.
- [ ] 3.4 Evidence — Record results, references, differences and unresolved checks in `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`. Update the roadmap after verification.
- [ ] 3.5 Visual — Compare Electron and GPUI screenshots of the same project and interaction at 1200×768 and 100%, then 900×650 and 120%, dark at 2×. Record geometry, focus, typography, icons, colors and intentional differences, including a detached check.

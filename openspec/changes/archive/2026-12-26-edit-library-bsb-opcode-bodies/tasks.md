## 1. Confirm baseline

- [x] 1.1 Desktop owner reconciles integrated Phase 253 files, records running Electron observations and captures in design.md before implementation, then reproduces the missing detached UDO route in GPUI.
- [x] 1.2 Model owner reuses the Phase 161 fixture in rust/crates/blue-data/tests/library_instruments_effects.rs and adds distinct overloads, exact duplicates, modern and classic declarations, empty lists and a wrong-owner case.

## 2. Detached editing

- [x] 2.1 Model owner implements typed preparation in resource/editing.rs and opcode.rs. Test atomic rejection, stale or repeated occurrence, no-op, comments, whitespace, unchanged source, tiny fonts, parameter IDs, preset recall, automation and canonical reload. Register any new integration suite in tests/all.rs.
- [x] 2.2 Desktop owner integrates library_item/{draft,editor_view,publish,conflict,shutdown}.rs. Exercise the real tab, keyboard focus, local undo, empty list, same-name switching, private completion isolation, IME, dock moves, stale callbacks, dirty parking, Save All, Revert, Cancel and Discard.
- [x] 2.3 Exchange owner uses disposable profiles and rust/libraries/storage.test.mjs to verify native save and Electron read and resave, one revision per change, stale competing writes, failed reload and lost acknowledgement. Exercise root plus private edits and private-only saves.
- [x] 2.4 Verify explicit transfer before and after saving, undo/redo to a clean project, independent binding and generated realtime and disk CSD by copy. Compare native and both WASM readers with live TypeScript. Cover any changed public bindings and negative inputs. Keep silent engine checks separate and opt-in.

## Delivery

- [x] 3.1 Checks — Run focused tests, `pnpm rust:libraries:test`, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`. Inspect untracked files.
- [x] 3.2 Licensing — Verify scope, fixture provenance, dependencies, notices and packaging against design.
- [x] 3.3 Review — Independently challenge the integrated change, especially stale owner and duplicate targeting, lost writes, project leakage, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected tests.
- [x] 3.4 Evidence — Update `openspec/specs/project-editing/evidence.md`, `openspec/specs/desktop-workbench/evidence.md`, openspec/electron-parity.md and openspec/roadmap.md with results and open checks.
- [x] 3.5 Visual — Compare matched Electron and GPUI screenshots at recorded widths, scales, zoom, theme and interaction states. Record differences and outstanding platform checks.

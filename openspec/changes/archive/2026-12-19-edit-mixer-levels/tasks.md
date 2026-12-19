# Phase 58 tasks

## 1. Level and geometry

- [x] 1.1 Extend `project/mixer/editing.rs` to identify automation ownership and accept manual dB changes. In `tests/mixer_inserts.rs` exercise −96, 0, +12, fractional precision, legacy outliers, invalid and automated targets, and parameter ID preservation.
- [x] 1.2 Extract shared fader geometry from `apps/blue-gpui/src/workbench/mixer/view.rs`. Check conversions against `mixer/fader-taper.ts` at endpoints, unity 512/729, intermediate travel, 36 px travel at minimum height (18 px moves half the scale), missing geometry and sequential zoom changes.
- [x] 1.3 Extend the named operation and projection through `rust/crates/blue-data-wasm/src/project.rs` and `rust/js/` where needed. Check declarations and JS tests against typed native failures, unknown fields, arrays and attempted inverse replay. Preserve existing wire forms.

## 2. Input and audio

- [x] 2.1 Implement relative pointer capture in `workbench/mixer/` and simulate no jump, reversal, release outside, loss of capture, active drag during docking, blur, zoom, stale revision and Escape. Assert one commit at most and exact cancellation.
- [x] 2.2 Wire keyboard, slider reset including outside the cap, numeric double-click, composition and accessible values. Verify bounds, manual editing under bypass, automated read-only reason, invalid text and undo/save from docked and detached views in `workbench/mixer_test/`.
- [x] 2.3 Compare XML, gain parameters and CSD in `rust/parity/mixer52.mjs`. Render unity and −12 dB from the same isolated signal before and after reload. Assert a ratio near 0.25119 within a justified PCM tolerance and a separate mute result. Document controls in the app guide.
- [x] 2.4 Through project history, verify the semantic label, stable identities, dirty state, commit, save, undo, redo, branch, competing drafts, failed save, no-op and stale rejection. Check playback invalidation on accepted changes only.

## Delivery

- [x] 3.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:test`, the locked format, build and Clippy checks with and without zoom-probe, the focused offline engine checks, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`.
- [x] 3.2 Licensing — Verify sources, scope and notices against the design. Recheck affected inventories and packaged notices if dependencies or bundled content change.
- [x] 3.3 Review — Independently review the integrated work against the scenarios, including failure and cancellation. Resolve findings and repeat affected checks before closing.
- [x] 3.4 Evidence — Record results, references, differences and unresolved checks in `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`. Update the roadmap after verification.
- [x] 3.5 Visual — Compare Electron and GPUI screenshots of the same project and interaction at 1200×768 and 100%, then 900×650 and 120%, dark at 2×. Record geometry, focus, typography, icons, colors and intentional differences, including a detached check.

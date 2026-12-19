# Phase 65 tasks

## 1. Settings and display state

- [ ] 1.1 Add validated enablement and profile edits in `project/mixer/editing.rs`. Test all five existing keys, unsupported values, undo/redo, saved preferences, XML reload and unmetered disk CSD. Compare with live `@blue/data` via `rust/parity/mixer52.mjs`.
- [ ] 1.2 Implement a deterministic meter state owner in `apps/blue-gpui/src/workbench/mixer/`. Check silence, floor, 0 dBFS threshold, unequal peaks, exactly one full-scale normalization, a one-window burst and clear with older frames queued, peak decay, numeric hold, clip timeout, clear-one and stale frame handling against `meter-store.ts` with a fake clock.
- [ ] 1.3 Test every tick, reference gain and color boundary against `meter-profiles.ts`, including K20, K14 and K12 and invariant absolute dBFS readouts. Verify one geometry calculation drives paint and hit targets across zoom and lane counts.
- [ ] 1.4 Extend the named operation and projection through `rust/crates/blue-data-wasm/src/project.rs` and `rust/js/` where needed. Check declarations and JS tests against typed native failures, unknown fields, arrays and attempted inverse replay. Preserve existing wire forms.

## 2. Real signals and lifetime

- [ ] 2.1 Connect Mixer Settings and the strip renderer in `workbench/mixer/view.rs` to the Phase 64 run. Test idle, unavailable, disabled, active, overload and clear by pointer and keyboard. Verify clear never dirties the document. Document the five scales and replay behavior.
- [ ] 2.2 Check narrow, maximized and floating views with mono, stereo and multichannel fixtures. Exercise detach, duplicate titles, resize, zoom, hide/reveal, stop, failed play, project replacement and restart. Count observer teardown, redraws and history entries without timing gates.
- [ ] 2.3 Demonstrate a real signal and silence on the expected strips. Compare observed meter readings with the engine output and matched running Electron captures. Keep real-signal acceptance open if only the idle layout or simulated data is verified.
- [ ] 2.4 Through project history, verify the semantic label, stable identities, dirty state, commit, save, undo, redo, branch, competing drafts, failed save, no-op and stale rejection. Check playback invalidation on accepted changes only.

## Delivery

- [ ] 3.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:test`, the locked format, build and Clippy checks with and without zoom-probe, the focused offline engine checks, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`.
- [ ] 3.2 Licensing — Verify sources, scope and notices against the design. Recheck affected inventories and packaged notices if dependencies or bundled content change.
- [ ] 3.3 Review — Independently review the integrated work against the scenarios, including failure and cancellation. Resolve findings and repeat affected checks before closing.
- [ ] 3.4 Evidence — Record results, references, differences and unresolved checks in `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`. Update the roadmap after verification.
- [ ] 3.5 Visual — Compare Electron and GPUI screenshots of the same project and interaction at 1200×768 and 100%, then 900×650 and 120%, dark at 2×. Record geometry, focus, typography, icons, colors and intentional differences, including a detached check.

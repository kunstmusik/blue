# Phase 59 tasks

## 1. Panner model and media layout

- [ ] 1.1 Add project-scoped `--audio-root` in `apps/blue-gpui/src/main.rs` and worker preparation in `workbench.rs`. Test disabled and outside-root access, independent Java settings, Save As and late completion. Document the opt-in.
- [ ] 1.2 In `project/score/render.rs` route simple Track AudioClip inputs into the appropriate mixer bus. Render a real linked track at output counts one and two, verify gate silence and upmix compensation, and retain unsupported-form diagnostics.

- [ ] 1.3 Extend `project/mixer/editing.rs` with typed settings and strip controls. Test all four laws, boost, every mode, disable and restore, crossed sides, hidden parameter IDs, invalid fractions and protected automated values.
- [ ] 1.4 Reuse `project/score/render/render_host.rs` and the existing host observer for channel counts. Exercise `packages/blue-data/src/score/audio/audio-layout.ts` cases through `rust/parity/audio-host.mjs`, including missing, mixed and multi-clip sources, non-clip events, bypassed and active stereo-generating effects.
- [ ] 1.5 Reconcile `project/csd/orchestra/routing.rs` and `routing/pan.rs` with the same observation input. Add native, Node and browser comparisons to `rust/parity/orchestra4.mjs` for mono, stereo, alternate output counts, pan bindings and unmetered disk/realtime output. Explain any per-project output change before accepting it.
- [ ] 1.6 Extend the named operation and projection through `rust/crates/blue-data-wasm/src/project.rs` and `rust/js/` where needed. Check declarations and JS tests against typed native failures, unknown fields, arrays and attempted inverse replay. Preserve existing wire forms.

## 2. Settings and strips

- [ ] 2.1 Add the gear, Panning section and appropriate controls in `apps/blue-gpui/src/workbench/mixer/`. Verify effective width labels at endpoints, independent reset values and gesture cancellation using the Phase 58 tests. Document the modes and automation boundary.
- [ ] 2.2 Test out-of-order host replies after Save As, undo, replacement, effect change and close. Confirm that the view and the next render agree on media classification without blocking render or requiring host I/O in WASM.
- [ ] 2.3 Render isolated channels through `blue-engine` for center, endpoints, width collapse and restoration, one-side boost, crossed Dual Pan and mono output. Check per-channel amplitudes and expected silence against the Electron fixtures.
- [ ] 2.4 Through project history, verify the semantic label, stable identities, dirty state, commit, save, undo, redo, branch, competing drafts, failed save, no-op and stale rejection. Check playback invalidation on accepted changes only.

## Delivery

- [ ] 3.1 Checks — Run `pnpm rust:verify`, `pnpm rust:ui:test`, the locked format, build and Clippy checks with and without zoom-probe, the focused offline engine checks, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`.
- [ ] 3.2 Licensing — Verify sources, scope and notices against the design. Recheck affected inventories and packaged notices if dependencies or bundled content change.
- [ ] 3.3 Review — Independently review the integrated work against the scenarios, including failure and cancellation. Resolve findings and repeat affected checks before closing.
- [ ] 3.4 Evidence — Record results, references, differences and unresolved checks in `openspec/specs/project-editing/evidence.md` and `openspec/specs/desktop-workbench/evidence.md` and `openspec/specs/csd-generation/evidence.md` and `openspec/specs/host-execution/evidence.md`. Update the roadmap after verification.
- [ ] 3.5 Visual — Compare Electron and GPUI screenshots of the same project and interaction at 1200×768 and 100%, then 900×650 and 120%, dark at 2×. Record geometry, focus, typography, icons, colors and intentional differences, including a detached check.

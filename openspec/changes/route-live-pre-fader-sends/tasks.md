## Implementation

Use csd/live_mixer/routing.rs for the plan, engine_plan/live.rs for preview ownership and blue-host/tests/live_mixer_routing.rs for the host proof.

- [ ] 1.1 Add a failing two-tap fixture. Compare ordered sites, disabled edges, feedback rejection and identifiers with Electron and the native graph contract. Verify unchanged native/WASM disk generation.
- [ ] 1.2 Implement admission, preview and publication. Test same names, reorder, cancellation, stale writes, remove/undo, undo across save, redo, branch, invalid destination, engine rejection and retry.
- [ ] 1.3 Measure paced-null stereo PCM with isolated dry, Pre and Post paths. Vary the fader and gates, retarget, bypass, recover, stop and replay. Exercise the ordinary Balance and shared transport fallback separately.

- [ ] 1.4 Preserve the stock DSP between distinct Pre and Post spans. Replace both spans, including any static Pre writes before post_start. Measure the old and new buses after retarget and bypass to detect duplicate gain or a residual send.

## Delivery

- [ ] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate builds, simulations, PCM and physical results for macOS, Linux and Windows. Identify unrun checks.
- [ ] 2.2 Licensing — Verify provenance, dependency inventories, bundle contents and notices against design.md.
- [ ] 2.3 Review — Obtain independent adversarial review of the integrated changes, failure and cancellation, stale work, platform limits and new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/csd-generation/evidence.md`, `openspec/specs/host-execution/evidence.md` and `openspec/electron-parity.md` with results and limitations. Reconcile the roadmap and run `pnpm spec:ready route-live-pre-fader-sends` before sync and archive.

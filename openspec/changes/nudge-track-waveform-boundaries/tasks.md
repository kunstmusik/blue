## Implementation

The lower Track waveform owns focus and range validation in track_clip/waveform.rs and waveform/edges.rs. ProjectHistory owns the edit.

- [ ] 1.1 Record the running Electron baseline in design.md before changing GPUI. Include the source, actual capture conditions, interaction order and intentional differences.
- [ ] 1.2 Start with failed GPUI focus and key tests. Reconfirm pointer In and Out, overlapping handles, slip and fade behavior in normal, zoomed, constrained and reversed views.
- [ ] 1.3 Implement frame targeting and focus in waveform/edges.rs and waveform.rs. Exercise 44.1, 48 and 96 kHz, mismatched output rates, off-grid edges, bounds, unavailable media, cancelled drag, stale callback, IME and platform conflicts.
- [ ] 1.4 Verify one history item per press, blocked redo preservation, savepoint, branch, undo/redo and reopen. Compare generated excerpt and offline PCM. Record physical key and pointer checks separately from simulated dispatch.

## Delivery

- [ ] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate builds, simulations, PCM and physical results for macOS, Linux and Windows. Identify unrun checks.
- [ ] 2.2 Licensing — Verify provenance, dependency inventories, bundle contents and notices against design.md.
- [ ] 2.3 Review — Obtain independent adversarial review of the integrated changes, failure and cancellation, stale work, platform limits and new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and `openspec/electron-parity.md` with results and limitations. Reconcile the roadmap and run `pnpm spec:ready nudge-track-waveform-boundaries` before sync and archive.
- [ ] 2.5 Visual — Compare matched Electron and GPUI screenshots in both sizes and states from design.md. Record differences and repeat after fixes.

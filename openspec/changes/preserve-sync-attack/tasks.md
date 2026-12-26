## Implementation

- [ ] 1.1 Compare single-reader TypeScript and Rust disk PCM and classify onset, interior, channel, fade and tail differences before changing synthesis.
- [ ] 1.2 Implement a bounded pass-relative native attack for ordinary and prepared Sync. Retain existing eligibility, table bounds and Re-Pitch.
- [ ] 1.3 Verify generated readers, source impulses, partial entry, rate conversion, authored fades and opposite-edge isolation. Compare paced-null and disk output with the independent Tracks fixture.

## Delivery

- [ ] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate builds, simulations, PCM and physical results for macOS, Linux and Windows. Identify unrun checks.
- [ ] 2.2 Licensing — Verify provenance, dependency inventories, bundle contents and notices against design.md.
- [ ] 2.3 Review — Obtain independent adversarial review of the integrated changes, failure and cancellation, stale work, platform limits and new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/csd-generation/evidence.md` and `openspec/electron-parity.md` with results and limitations. Reconcile the roadmap and run `pnpm spec:ready preserve-sync-attack` before sync and archive.

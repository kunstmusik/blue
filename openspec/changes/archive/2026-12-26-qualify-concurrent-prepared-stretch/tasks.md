## Implementation

The host owns reader lifetimes. Add checks in rust/crates/blue-host/tests/prepared_track_media.rs alongside the existing single-Track stretch test.

- [x] 1.1 Establish existing one-Track stretch and Original ramp controls. Add two-Track deterministic plan, derivative reuse, changed source, capacity, small-step and ramp refusal cases.
- [x] 1.2 Add overlapping fixed-tempo paced-null captures to prepared_track_media.rs. Compare independent and combined output with offline PCM and document tolerances. Verify each Track gate and same-file reuse without cross-talk.
- [x] 1.3 Exercise replacement, cancel, failure, Stop and replay. Fix any localized ownership defect and verify temporary files and readers retire. Record the missing variable-tempo oracle as a follow-up.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate builds, simulations, PCM and physical results for macOS, Linux and Windows. Identify unrun checks.
- [x] 2.2 Licensing — Verify provenance, dependency inventories, bundle contents and notices against design.md.
- [x] 2.3 Review — Obtain independent adversarial review of the integrated changes, failure and cancellation, stale work, platform limits and new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/host-execution/evidence.md` and `openspec/electron-parity.md` with results and limitations. Reconcile the roadmap and run `pnpm spec:ready qualify-concurrent-prepared-stretch` before sync and archive.

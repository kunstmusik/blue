## Implementation

Exercise apps/blue-gpui/src/engine/server.rs and workbench/libraries.rs with scoped test counters and controlled helpers.

- [ ] 1.1 Repeat start, Stop, replay and close across two projects. Inject delayed status and meter replies after replacement. Count process, reader and subscription ownership after draining. Verify a qualified silent engine separately.
- [ ] 1.2 Stall library reads and a simulated Blue Share write. Replace the query, close and reopen, drain stale replies and verify unrelated UI work proceeds. Check no blind retry and no retained workers or callbacks after shutdown.
- [ ] 1.3 Treat the Libraries panel and the profile-wide Blue Share session as different owners. Count SQLite leases and network work. Verify close veto during a write, forced window loss, same-account recovery, cross-account isolation and eventual teardown of the shared native worker against a loopback origin only. Set BLUE_VERIFY_USER_DATA_PATH and BLUE_LIBRARY_LEGACY to separate fresh temporary directories. Use synthetic accounts and no production services.

## Delivery

- [ ] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate simulated, runtime and physical results on macOS, Linux and Windows. Keep unavailable checks open with a next step in platforms.md.
- [ ] 2.2 Licensing — Verify provenance, notices and unchanged distribution inventories against design.md.
- [ ] 2.3 Review — Obtain independent adversarial review of failures, scope, evidence, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md`, electron-parity.md and the roadmap with results and limits. Run `pnpm spec:ready count-retired-playback-and-workers` before archive.

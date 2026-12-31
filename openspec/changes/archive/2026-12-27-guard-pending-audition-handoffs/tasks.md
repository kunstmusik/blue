## 1. Playback admission

- [x] 1.1 Exercise a Blue Live trigger before submission, cancellation, a competing audition yield, repeat refusal with and without an input lease, and a fresh trigger after the worker declines the yield.
- [x] 1.2 Exercise Score and Scene starts with an older parked observation and an outstanding receipt. Check refusal and recovery.
- [x] 1.3 Guard Workbench and Player admission and Blue Live preparation. Keep worker-side held-note and stale-run protection.
- [x] 1.4 Exercise Workbench Stop on idle Project Audio and during an accepted separate handoff with a delayed positive worker reply. Verify that a refused handoff clears its notice before another trigger.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:test audition_yield`, `pnpm rust:ui:test preparation_tests`, `pnpm rust:ui:test pause_audition_test`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm original desktop code, unchanged dependencies, notices and packaging.
- [x] 2.3 Review — Independently review both race directions, stale receipts, held input, repeat and cancellation. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and the Electron parity inventory. Separate simulated checks from engine and physical results.

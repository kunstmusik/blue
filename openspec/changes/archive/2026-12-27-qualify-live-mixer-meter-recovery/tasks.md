## 1. Qualify shared mixer meters

- [x] 1.1 Compare host, desktop and Electron sequence handling. Verify stale and mismatched windows cannot return after invalidation, later valid readings recover and a fresh pass accepts independent sequences.
- [x] 1.2 Exercise real shared Scheduled playback with paced null capture, Stop, replay, stale peak clear, fader attenuation, inverse replay and completion. Compare both Master lanes with the same PCM and verify held C4 continuity.
- [x] 1.3 Verify recovery between display polls replaces the old clip latch, hold, numeric maximum and RMS while retaining explicit peak clear boundaries.

## Delivery

- [x] 2.1 Checks — Run pnpm rust:ui:test live_meters, pnpm rust:ui:test recovery_between_polls, the exact ignored shared_meters_follow_held_stereo_pcm_after_stop_replay_level_and_undo null capture, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Inspect new files.
- [x] 2.2 Licensing — Confirm the existing fixture, ownership, dependencies, notices and packaging against the design.
- [x] 2.3 Review — Independently challenge delayed publication, same-drain recovery, retired passes, capture isolation and level comparisons. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` with measured readings, PCM results and limits, distinguishing simulated faults from real capture. Update openspec/electron-parity.md and openspec/roadmap.md.

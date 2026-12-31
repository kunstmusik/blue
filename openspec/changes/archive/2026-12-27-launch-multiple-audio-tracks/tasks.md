## Implementation

- [x] 1.1 Qualify stereo Original cells together and retain per-Track identity, offsets, finite durations and repeat modes through canonical reload. Reject ineligible cells before capture. Check 1024 and 1025 meter points and count media requests.
- [x] 1.2 Validate every binding and stage the authorized reader set atomically. Verify reader, simultaneous start and retained voice limits, stale or missing sources, grant refusal and malformed bindings. Replace the first source during the second byte comparison and verify rejection.
- [x] 1.3 Exercise a two-Track launch with independent loop lengths, source replacement, partial cancellation in both directions before Ready, Track Stop, Stop All, silence and fresh replay using paced-null stereo capture.

## Delivery

- [x] 2.1 Checks — Run focused audio scene and existing audio bin tests, paced-null captures, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`. Distinguish simulated, PCM, platform and physical checks.
- [x] 2.2 Licensing — Verify destination licenses, source, dependencies, packaging and notices against the design.
- [x] 2.3 Review — Obtain independent adversarial review of Track routing, repeat timing, grants, failure, cancellation and teardown. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/csd-generation/evidence.md`, `openspec/specs/host-execution/evidence.md`, `openspec/specs/desktop-workbench/evidence.md`, `openspec/electron-parity.md` and the roadmap. Run `pnpm spec:ready launch-multiple-audio-tracks` before sync and archive.

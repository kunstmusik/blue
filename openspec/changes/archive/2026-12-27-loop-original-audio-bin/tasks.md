## Implementation

- [x] 1.1 Check a single looping Original cell and its scene without media access. Verify canonical reload, one finite reader, 64, 96 and 128-frame periods at two tempi and existing unsupported profiles.
- [x] 1.2 Preserve one-shot encoding and publish the reader and loop bits together. Test denied media, missing reader support and failure handling.
- [x] 1.3 Capture two repeat boundaries, stereo levels, Stop, silence, revoked launch and fresh replay with controlled paced-null media. Verify desktop ownership and source replacement, queued launch, a real mode edit, stale commands, Track Stop and global Stop during playback.

- [x] 1.4 Check active-member and whole-scene relaunch, command idempotence and unrelated Score voices in the native reconciliation suite. Rebuild the matching engine and verify the sound of a repeated launch.

- [x] 1.5 Verify delayed bin, Track Stop, scene and Return actions across same-instance relaunch, later observations, unrelated Tracks and partially cancelled scenes.

- [x] 1.6 Advance only the worker observation and reject stale Stops before they alter deferred requests. Check again at deferred dispatch and compare Escape cancellation with the surviving queued members.

## Delivery

- [x] 2.1 Checks — Run focused native and paced-null cases, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and `git diff --check`. Separate platform, simulated, PCM and physical results.
- [x] 2.2 Licensing — Confirm source, runtime, build and packaging scopes, dependencies and notices against the design.
- [x] 2.3 Review — Obtain independent adversarial review of timing, ownership, grants, stale launches, Stop and replay. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/csd-generation/evidence.md`, `openspec/specs/host-execution/evidence.md`, `openspec/specs/desktop-workbench/evidence.md`, `openspec/electron-parity.md` and the roadmap. Run `pnpm spec:ready loop-original-audio-bin` before sync and archive.

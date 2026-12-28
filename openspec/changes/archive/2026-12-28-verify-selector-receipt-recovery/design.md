## Context

Electron packages/blue-app/src/main/live-mixer-playback.integration.test.ts around line 2834 examines controls across lost publication responses. The native Rust host can reconcile a matching route snapshot only for a serialized, identifiable publication. The ordered selector tests cover sound and the validator. A session-level test must also observe actual requests and authority.

## Decisions

Exercise the existing scripted peer with a disposable project, a controlled inert-label comparison and real client transport. Track request order. A matching applied revision must supersede old handles exactly once. A mismatch cannot install new control authority. Do not infer delivery from numeric or selector values alone. Keep a lost publication response distinct from a staging timeout and do not repeat an uncertain write.

## Risks and verification

Exercise exact recovery and rejection of contradictory state. Distinguish a simulated unknown outcome from dropping packets on a real network. Retain independent native PCM evidence from Phase 309c. If the harness cannot establish correct recovery, leave its claims open. Revert test fixtures independently of production.

## UI scope

No visible change. The test does not drive an OS dialog or an audio device.

## Constitution and license review

Original Rust host tests with existing project fixtures and ZeroMQ dependency. No external material, OS service change, packaging work or Node runtime.

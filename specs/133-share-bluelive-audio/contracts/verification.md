# Verification and parity

Run the same functional scenarios in Render on Play and Always On. Include a deliberately powered stop, automatic cold playback, a warm project, old-sidecar capability absence and device loss. Use synthetic Blue-authored fixtures or disposable copies. Do not modify shared examples.

| Criterion | Evidence | Required observation |
| --- | --- | --- |
| SC-001 | Power and host traces plus captured stems and Master | One owner per scenario, exactly one initialization of global and always-on work, preserved Track and Clip state across Live input, no unexpected transport start |
| SC-002 | Fake clock, event and activation log | 32 repeat periods, 100 mixed input cycles per mode, exact starts and releases, no leftovers, no catch-up after stalls |
| SC-003 | Three editor sources × four transport states × two modes, valid and invalid text | One request and one disposition each, raw payload and real diagnostics, no startup rerun or stale resend |
| SC-004 | Header, body, draw, pitch change × three encodings × both modes | Correct per-note templates, routing and fields, simultaneous chord attack and release, direct overlaps only, ten same-row moves with zero extra starts, silence on cold edits |
| SC-005 | Single disk CSD, startup and applied definitions, captured Master, export and history comparison | Equal PCM on the defined interval, no transient data written, scoped cleanup and unchanged fixtures |
| SC-006 | Packaged keyboard and device walkthrough | One discoverable Power, useful status and error feedback, no stuck notes or focus theft |
| SC-007 | Shared Score generator tests and project-performance native integration | Match deterministic output and Track routing. Verify silent parked Score, two Play cycles, a backward seek before the initial reader window without re-running setup, continuous held input and one host. Reject stale, invalid and oversized results without changing authored state. |

## Render oracle

1. Use a known deterministic source pair including a p1/p3-sensitive instrument, a tuned roll, named target, one stateful return, and a timeline control note at the same pitch. Specify sample rate, ksmps, output configuration, tempo, settings, mixer state and deterministic initialization. Run 44,100 and 48,000 Hz as references plus an existing alternate supported configuration. Include an unshared instrument path without the mixer.
2. Compute expected fields, routing and order from authored inputs and the documented gesture sequence. Compare independently with admission and actual start/release frame receipts. Test scheduled intervals against expected offsets, including a late cancellation. Never derive expected notes solely by replaying observed output.
3. Prepare one standalone disk CSD per scenario from the same authored project and equivalent deterministic inputs at the agreed applied frames. Include current applied definitions, earlier sounding versions, routing, automation and release offsets. Use an independent stock Csound process. Compare exact Master samples from a common start through a fixed end after the last release. Preserve normal disk output separately without injected performance input. Do not align by trimming leading silence or ignore internal gaps.
4. Keep arbitrary Evaluate outside the authored render guarantee. Compare a reproducible evaluated score event with its explicit disk equivalent. For invalid input and deliberate state changes verify delivery, diagnostics, survival or truthful failure and recovery. A void API return alone proves no audible event.
5. Retain revision, runtime and plugin identities, settings, receipts, CSD, raw captures, sample counts and first mismatching channel/frame. Report failed, skipped and inconclusive cases separately. Null-device tests prove correctness only. Physical listening, driver continuity and assistive technology remain [desktop qualification](../../../docs/desktop-audio-qualification.md) work.

Keep deterministic work counts and audio checks in ordinary CI. Existing controlled performance budgets and collection rules in the [performance guide](../../../docs/performance-testing.md) still apply. Do not add hosted timing gates.

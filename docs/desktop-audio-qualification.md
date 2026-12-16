# Blue 3.0.0 desktop audio qualification

Complete this checklist against one release candidate on macOS arm64, Windows
x64, and Linux x64. The stable 3.0.0 preflight requires each named row to be
checked exactly once and to end with a Markdown link labeled `Evidence`.
Link the candidate's report for that row and verify the underlying results.
Leave rows open when a run fails, lacks coverage, or is inconclusive.
Prerelease builds remain available for collecting evidence.

Record the Blue revision and package hash, Csound CLI and loaded library
builds, audio plugins, OS, device, backend, measured buffer period, clock,
project, and engine mode. Link raw artifacts and verdicts. Preserve failed
and inconclusive trials alongside passes. Use copies of legacy projects so
an editor save cannot replace an author's original.

## Physical audio

- [ ] macos-audio Check the packaged macOS arm64 candidate on physical audio.
- [ ] windows-audio Check the packaged Windows x64 candidate on physical audio.
- [ ] linux-audio Check the packaged Linux x64 candidate on physical audio.

For each platform, record the opt-in workload case counts and use the actual
shipping sidecar with matching stock double Csound 7. Observe the physical
callback period, deadlines, xruns, and PCM with a validated driver trace or
equivalent instrumented loopback aligned to native Master frames. The macOS
CoreAudio capture procedure and equivalent evidence requirements are in the
[performance guide](performance-testing.md#macos-coreaudio-capture).

- **Shared Score and Clips** — Run the 512-frame reference profile at 44.1 and
  48 kHz with eight passes in Render on Play and Always On. Include Score and
  Clips handoff and Return, cold reader entries, a warmed graph, and release
  tails. Compare native Master against both the ordinary Score control and
  one independent stock Disk CSD reconstructed from the performed history.
  Run the slow offline and legacy controls in the contract. Report only
  measured passing combinations as qualified. Runtime availability follows
  the capabilities and readiness of the active session.
  [Shared playback contract](../specs/129-shared-score-clips-playback/contracts/parity.md)
- **Mixer effects** — Exercise Score, Clips, and shared playback. Cover both
  active engine modes and an edit while Always On is parked followed by Play.
  Use the prescribed paired direct and interactive workloads and exercise the
  real Mixer gestures. Retain paired runs at 512 frames and the smallest
  supported test buffer. Match the 48-insert workload at 48 kHz and `ksmps=64`.
  Verify audible edit order independently from document revision, including
  nonconsecutive revisions, delayed acknowledgement, and failed adoption.
  Capture active and draining effects, ownership, and applied sample frames.
  [Physical mixer procedure](../specs/130-live-mixer-effects/quickstart.md#physical-device-acceptance)
- **Orchestra edits and mixer routing** — At both rates and both buffer sizes,
  run the applicable Score, Clips, and shared profiles in both modes with
  unchanged scheduling defaults. Run one warmup and eight alternating
  baseline/edit pairs with two sounding sources, 48 stateful inserts, a held
  release, and a repeating Clip or corresponding Score material. Retain cold
  starts separately. Exercise Room, retarget, rapid Undo, nested returns,
  removal and fresh Undo, and simultaneous instrument Apply. Compare the
  authored and performed output to the corresponding standalone Disk CSDs.
  [Orchestra contract](../specs/131-dynamic-orchestra-crud/contracts/parity.md#opt-in-device-runs)
  · [Routing contract](../specs/132-dynamic-mixer-routing/contracts/parity.md#controlled-measurements)
- **Blue Live and Piano Roll** — In both modes, listen to a zero-Track set
  and a layered Score and Clip. Check release tails, device replacement and
  overlapping hardware MIDI, Virtual Keyboard and audition notes. Disconnect
  the MIDI device during a hold and confirm the remaining voices continue.
  Capture the driver and Master evidence for the
  [Spec 133 performance scenarios](../specs/133-share-bluelive-audio/quickstart.md#hands-on-pass).

Record callback p99 and worst duration, overload counters, PCM, trace
anchors, preparation and application times and frames, CPU windows, resource
high-water marks, and reference hashes. The steady-state mixer budget at
48 kHz and `ksmps=64` is at most two additional percentage points of one
performing core for the 48-insert workload. Require zero missed deadlines,
underruns, or inserted, dropped or repeated output samples. Hosted jobs and
null-device comparisons contribute functional coverage. Physical sign-off
requires observed callbacks and frame-aligned audio on the matched device.

## Native desktop

- [ ] macos-desktop Check the packaged macOS arm64 candidate with native keyboard input, IME, and a screen reader.
- [ ] windows-desktop Check the packaged Windows x64 candidate with native keyboard input, IME, and a screen reader.
- [ ] linux-desktop Check the packaged Linux x64 candidate with native keyboard input, IME, and a screen reader.

Exercise all four stories in both the Orchestra and routing specs in both
engine modes. Use physical shortcuts in the main, detached, and Track
instrument editors at normal window size. Observe native IME composition
and cancellation, Apply, Escape, popup dismissal, focus recovery, accessible
progress and pending reasons, meters, and failed edit recovery. Cover Library
isolation, independent copy, Send moves, Undo/Redo, and project replacement.
Record the IME and screen reader used, the mode and window for each workflow,
and what the tester observed. Link the packaged keyboard and browser results
and record any missing native checks separately.
[Orchestra procedure](../specs/131-dynamic-orchestra-crud/quickstart.md)
· [Routing procedure](../specs/132-dynamic-mixer-routing/quickstart.md)

For [Spec 133](../specs/133-share-bluelive-audio/quickstart.md#hands-on-pass),
record how a musician finds Power, triggers a set, draws and cancels a note,
uses All Notes Off and recovers from an invalid evaluation. Check native IME
confirmation without submission, focus and screen-reader feedback in the main
and detached windows. Record the actual MIDI device and accessibility tools.
Automated keyboard input and null output leave these observations open.

## Candidate verification

- [ ] macos-candidate Record the packaged macOS arm64 candidate builds, tests, and compatibility results.
- [ ] windows-candidate Record the packaged Windows x64 candidate builds, tests, and compatibility results.
- [ ] linux-candidate Record the packaged Linux x64 candidate builds, tests, and compatibility results.

On the candidate revision, run the native unit and integration tests, browser
and renderer tests, package builds, data API documentation checks, type checks,
workspace tests, lint, and whitespace checks referenced by the specs. Record
counts, skips, timing exceptions, and failures. Link the packaged-app and live
Orchestra verifiers with the required routing checks. Confirm the loaded
Csound versions, current and old peer behavior, readiness and capability
negotiation, default behavior, optional route automation, and legacy fallback.
Include pinned stock Csound 7.0 as specified by the routing contract.
Reuse common workspace and CI results across platform reports when those
results apply to the same candidate. Link qualification results from each
spec's success criteria and record final release acceptance there.
[Shared playback procedure](../specs/129-shared-score-clips-playback/quickstart.md)
· [Mixer effects procedure](../specs/130-live-mixer-effects/quickstart.md)
· [Orchestra procedure](../specs/131-dynamic-orchestra-crud/quickstart.md)
· [Routing procedure](../specs/132-dynamic-mixer-routing/quickstart.md)

Include the [Spec 133 verification matrix](../specs/133-share-bluelive-audio/contracts/verification.md)
with actual native and sidecar case counts, independent renders and skipped
or inconclusive scenarios for each packaged candidate.

The three-platform routing and packaging results for `f0eba168a` remain
recorded with the original verification. Use these as a baseline for the
integrated candidate. [Cross-platform routing evidence](../specs/132-dynamic-mixer-routing/quickstart.md#cross-platform-routing-evidence)

## macOS audio investigations

- [ ] macos-silent-buffer Resolve the 256-frame silent buffer at native frame 77,056 in the direct shared playback trial.
- [ ] macos-missed-clip-launch Resolve the missed reserved Clip launch at 48 kHz and a 512-frame callback, before the first mixer edit.

For the silent buffer, correlate physical PCM, callback timestamps, producer
progress, and per-thread scheduling with simultaneous observations. Preserve
the original evidence and identify the cause with a correlated trace. Use the
matched macOS candidate trial to verify continuity and parity.
[Original observations](../specs/130-live-mixer-effects/quickstart.md#round-1-diagnostics-after-add04245b)

For the missed launch, capture the reservation frame, source preparation,
publication, and acknowledgement alongside transport and audio timing. Retain
the first failed trial. Record the explanation and a verified launch on the
intended quantized boundary, plus continuity and disk parity through that
boundary.

The [Mac development trials](../specs/129-shared-score-clips-playback/mac-audio-diagnostics.md)
include repeat launches and late reservations. They leave both original
incidents open.

## Original qualification tasks

These tasks moved to the named checks above. The feature specs still define
their workflows and thresholds.

| Spec                                                     | Physical audio         | Native desktop         | Candidate verification       | macOS investigations |
| -------------------------------------------------------- | ---------------------- | ---------------------- | ---------------------------- | -------------------- |
| [129](../specs/129-shared-score-clips-playback/tasks.md) | T043, T046             |                        |                              |                      |
| [130](../specs/130-live-mixer-effects/tasks.md)          | T038, T046             |                        | T040                         | T038                 |
| [131](../specs/131-dynamic-orchestra-crud/tasks.md)      | T062, T080, T085       | T061, T081, T085       | T063, T081                   |                      |
| [132](../specs/132-dynamic-mixer-routing/tasks.md)       | T067, T074, T082, T085 | T066, T075, T083, T086 | T066, T068, T076, T084, T087 | T082, T085           |

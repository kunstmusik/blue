# Mac playback diagnostics, 2026-12-14

The original 48 kHz launch succeeded in eight consecutive repeats. Moving
the request closer to the beat reproduced the same rejection at two different
stages. All 20 captures remained continuous, including the four incomplete
trials. The original missed launch and the separate 256-frame output gap
remain open in [desktop qualification](../../docs/desktop-audio-qualification.md#macos-audio-investigations).

## Setup and scope

- Apple M3 Pro, macOS 27.0.1 arm64, built-in stereo device 109, AuHAL,
  double-precision Csound 7.1.0 at `d0a1283ef`, `ksmps=64`. The local Release
  Blue engine was built from `add04245b`. The test harness used the raw
  capture checks in `06762d15f` and launch instrumentation in `e4d8ee68e`.
- A local observer recorded callback timestamps, overloads and Float32 PCM
  before silencing the test signal. It measured actual AuHAL sleep calls on
  the producer thread. It did not instrument the kernel scheduler. The
  device returned to 44.1 kHz and 512 frames after the tests.
- The [CoreAudio verifier](../../scripts/performance/convert-coreaudio-fixture.mjs)
  checked independent start and end anchors and every intervening Master
  frame, including the stock close fade. The comparison used a separate
  unmodified Csound 7.1 CLI and one CSD for each completed trial.
- These are development probes. They omit the full packaged matrix, paired
  CPU acceptance and listening tests. The original gap was in shared
  playback. The direct routing control exercises a different path.

## Results

| Trial IDs | Rate (Hz) | Callback frames | Outcome |
| --- | ---: | ---: | --- |
| direct44 | 44,100 | 512 | All 705,664 frames matched the direct disk render. |
| direct48a, direct48b | 48,000 | 256, 512 | All 768,064 frames per trial matched the direct disk render. |
| m1–m8 | 48,000 | 512 | Eight launches, 2,518,528 captured frames and 4,919 callbacks. All passed. |
| s1, s2, s3 | 48,000 twice, 44,100 once | 256 | All three shared playback trials passed. |
| before, after | 48,000 | 512 | Both requests reserved beat 5 and completed the edit sequence. |
| early | 48,000 | 512 | Blue confirmed readiness. The subsequent Add arrived too late for the test's required edit order. |
| tight, near, near2 | 48,000 | 512 | The reserved beat passed before readiness. No mixer edit ran. |

Across the 20 captures, 6,705,344 frames matched the native Master at
device precision. All 16,389 observed callback periods met their deadlines
with zero reported overloads or timestamp gaps. The 16 completed trials
also matched the independent render byte for byte over all 6,305,472 captured
stereo frames. For the shared tests this comparison ends at Stop. The disk
render includes another two seconds of tail. No disk verdict was assigned
to the four incomplete trials.

## Launch timing

The shared probes adapted the [cold mixer integration case](../../packages/blue-app/src/main/live-mixer-playback.integration.test.ts)
to a 48-insert project with an active Score, a quantized Clip, Add, Library
Paste and an intentionally invalid delay. The original probe requested the
Clip after a two-second timer. The eight repeats reserved beat 5 with 23,296
frames remaining at the first snapshot. Blue confirmed readiness in
45.047–68.196 ms, leaving at least 20,224 frames. The integration check
also verified the applied Clip frame against its reservation.

The phase probes varied only the timer. Use the observed native frames,
since a JavaScript timer cannot guarantee a particular musical position.

| Trial | Timer (ms) | Frames left at first snapshot | Last observed stage |
| --- | ---: | ---: | --- |
| early | 1,920 | 2,944 | Ready with 384 frames left. The first Add landed at 101,888 after the reserved frame 98,624. |
| tight | 1,960 | 1,344 | Reservation confirmed after 12.45 ms. Preparation took 14.41 ms. The pre-publication read was 192 frames beyond the target. |
| near, near2 | 1,980 | 320 | Both reservation confirmations already reported `missed/unready` after about 12 ms, before preparation began. |
| before, after | 1,990 and 2,010 | 23,808 and 22,784 | Both had crossed into the next beat interval before reservation. |

The [engine contract](contracts/engine.md#one-audio-boundary) requires the
original crossing to be honored or the request rejected. A deterministic
test verifies that an expired reservation leaves Score active and publishes
no replacement. An unwritable trace path also leaves an accepted launch
intact. The trace belongs to one pending launch and is written after cleanup.
See the [capture instructions](../../docs/performance-testing.md#measurement-inventory).

The earlier failed launch had no stage trace. These probes establish two
ways to get its diagnostic, but cannot identify which occurred then. Preserve
the original failure and correlate any recurrence with native receipts.
Likewise, zero new dropouts cannot explain the [original gap at frame 77,056](../130-live-mixer-effects/quickstart.md#round-1-diagnostics-after-add04245b).

## Evidence identity

The reference Mac retained the local run manifest `results.json` with trial
IDs, launch milestones, hashes for the Master, stock replay, raw callback
trace and wait samples. For a repeat, retain the underlying files and the
actual scheduler trace with the candidate report.

| Artifact | SHA-256 |
| --- | --- |
| Blue engine | `3a3a3a9ed527a458af4f9ccdb6aa61ffd3c9b3f9fa2d3b2c009478ef82e10473` |
| Installed framework | `9382c43676b5f62ca2314f0a91cd55290ed384bb33c84797fe9485de49901bd6` |
| Installed AuHAL | `e8a8775eb65051d48809614e96670bd7394ec702cfffdba2d179f5325fd7dc10` |
| Reference framework | `75b33ce0e6ce38ae59825bc8dcdf4989c811049935ec5abb8805b41f32ff67d3` |
| Run manifest | `1c8524264b5075a7172d8bfdfd41ce60e5568e7d713e88beaab06f30431af775` |

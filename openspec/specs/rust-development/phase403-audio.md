# Phase 403 — Cancellation at 64 frames per block

The [original four-second Exchange study](phase403-original.csv) missed the cancellation window in **5 of 20 measured attempts**. The [larger synthesis workload](phase403-stacked.csv) caught all 20. Every attempt in both series, including the six warmups and five missed windows, preserved the destination, cleaned staging and passed recovery checks. The original opt-in test failed as designed after checking the final retry.

## Method

The [desktop harness](../../../apps/blue/src/workbench/offline/tests/authoring/exchange/lifecycle.rs) ran on `ffdabf32c` plus the Phase 403 harness and concurrent test-only work. Rust 1.101.0, Apple silicon, macOS 27.0.1 (26A434). Use the [Phase 400 build, private environment, engine and libzmq hashes](phase400-audio.md) from `ee570a411`. The client is the debug GPUI test executable. Run the following filters separately in this order with fresh temporary roots and `--ignored --nocapture --test-threads=1` from `apps/blue`. No physical output or installed desktop launch.

1. `desktop_exchange_cancel_original_64` uses [Exchange](../../../rust/fixtures/exchange-study.blue), SHA-256 `3714d0da65fa3d98469181c953836308c18520992209e9323ba305eca49f3b73`.
2. `desktop_exchange_cancel_stacked_64` averages 256 in-phase oscillators per Pulse voice, SHA-256 `1f43a94fd6fe381dc7c7a407e7d68ab344bb6f6a3d404d8c40af9b6a0a8b66f6`. Only the Pulse instrument source changes. Retry timing includes CSD generation, compilation and synthesis. Score density, block size and expected PCM stay fixed.

Hashes precede identical step and gain edits. Both studies render 48 kHz stereo PCM16 with 64-frame control periods. Three warmups precede 20 measured pairs per test. The harness holds the worker before startup to attach the observer. It releases the worker once and never pauses synthesis. At the first raw report of at least 200,000 audio microseconds, it creates a competing destination, then clicks the rendered Cancel control through simulated GPUI events. The file picker is simulated. After worker release, it checks the highest progress through click entry and the timestamp immediately after the request inside `Job::cancel`. Progress can arrive in batches.

All 46 triggers were exactly 5%. The original reported 4,001,333 audio microseconds by the request in measured pairs 12, 15, 16, 17 and 22. Pair 17 had finished reporting by click entry. The other four reached the reported end during dispatch. These are missed windows even with a Cancelled diagnostic. No assertion on destination integrity, cleanup or retry failed. Every retry produced 192,064 stereo frames. The checks cover pitch, gain, onset, duration, polarity, silent regions, clean saved history position, project bytes and an empty output directory.

## Observations

The table excludes warmups and missed windows. Values are median and range, with nearest-rank p95 only for the 20 valid stacked attempts. Times use monotonic microseconds in the raw files, relative to each test's origin. Rates divide verified WAV seconds by elapsed seconds from retry through observed publication.

| Boundary                                  |           Original, 15/20 |            Stacked, 20/20 | Stacked p95 |
| ----------------------------------------- | ------------------------: | ------------------------: | ----------: |
| Reported progress at click entry          |               29% (6–99%) |             10.5% (5–27%) |         26% |
| Reported progress at request              |               37% (6–99%) |             21.5% (6–35%) |         34% |
| Trigger to click entry (ms)               |       0.166 (0.098–0.343) |       0.321 (0.140–2.158) |       1.041 |
| Click entry to request (ms)               |       5.332 (3.674–9.128) |       6.454 (3.815–9.678) |       9.434 |
| Request to observed worker release (ms)   |    48.881 (42.527–52.425) |    52.630 (40.649–59.376) |      57.778 |
| Retry to observed WAV publication (ms)    | 158.327 (132.048–174.875) | 151.421 (137.520–283.327) |     197.464 |
| Verified audio seconds per elapsed second |    25.273 (22.881–30.302) |    26.425 (14.123–29.096) |      28.240 |

The trigger was matched. Dispatch progress varied substantially. A report below 100% cannot establish the actual stop frame. Worker release bounds cleanup without locating exact process exit. Polling, scheduling, filesystem cache, power and concurrent development work were uncontrolled. Keep the original's short window open. A future controlled comparison needs 20 valid measured pairs, retaining every miss, and independent process retirement evidence. Installed application, Electron and other platform measurements remain separate. These opt-in observations set no CI speed thresholds.

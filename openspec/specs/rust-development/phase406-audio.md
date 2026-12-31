# Phase 406 — Offline render cancellation

## Method

Apple silicon, macOS 27.0.1 (26A434), Rust 1.101.0, debug GPUI test client on `69f5736e4` plus the Phase 406 changes. The [raw samples](phase406-cancellation.csv) retain warmups, missed windows and verified retries. The first series used the existing pre-change test executable. Its exact source revision was not verified, so it provides context only. It caught all 20 measured windows after [Phase 403](phase403-audio.md) missed five. The difference illustrates run-to-run variability.

Use the [Phase 400 build and private environment](phase400-audio.md) with the same packaged Apple silicon engine, libzmq and Exchange fixture, verified by SHA-256. Run `desktop_exchange_cancel_original_64`, `desktop_exchange_cancel_prelocated_64` and `desktop_exchange_cancel_stacked_64` separately, in order, with `--ignored --nocapture --test-threads=1`. Each uses three warmups and twenty measured pairs. The larger control workload uses the Phase 403 source variant. No device audio or installed desktop launch. Cache state, disk pressure and other machine activity are uncontrolled.

The [harness](../../../apps/blue/src/workbench/offline/tests/authoring/exchange/lifecycle.rs) releases the worker once. It never pauses synthesis. The first parsed report of at least 200,000 audio microseconds triggers exclusive creation of a competing file, then a click on the rendered Cancel button. The original helper locates the control and pumps the executor between events. The prelocated variant moves the pointer before startup, then dispatches both button events after the trigger without an intervening executor drain or human dwell. It checks cancellation has not occurred on press. The input and file picker are simulated. The engine and file operations are real.

Times are monotonic microseconds relative to each series. Audio positions are the largest reports parsed through the stated boundary. An end report by the request fails the trial even if the destination survives. The final trials also reject a known reap before release dispatch on the prelocated path or before click entry on the other paths. No wake-only sample was reaped before click entry. Blank fields mean uninstrumented or unobserved. The request timestamp immediately follows the wake in `Job::cancel`, so the worker can record an earlier timestamp. The first successful process wait and the worker's observation of cancellation are independent. Output can still be draining after exit. A kill attempt does not prove what ended the process. Reported progress cannot establish the exact frame interrupted. Cleanup includes desktop polling for worker release, which runs separately at 75 ms intervals.

## Results

The wake-only implementation kept the old progress reader. Its original trial failed on measured pairs 10 and 19. Pair 10 advanced from 3.08 s to 4.001333 s during the click. Pair 19 had reported the end before click entry. All 20 prelocated and all 20 stacked windows were eligible. The prelocated gesture still left a median 1.48 s of reported audio by the request on the original fixture. That motivated waiting for readable Unix progress instead of parking the reader after an empty read.

With the worker wake and interruptible Unix progress reads together, all 20 measured windows in each series passed. Each column shows median / nearest-rank p95 across the twenty measured pairs. Times exclude warmups. The trigger was 5% of the four authored seconds. The first row reports the audio position when cancellation was requested.

| Boundary                           |      Original |    Prelocated |         Stacked |
| ---------------------------------- | ------------: | ------------: | --------------: |
| Reported audio (s)                 |   2.40 / 2.56 |   0.24 / 0.24 |     0.40 / 0.44 |
| Trigger to request (µs)            | 3701.5 / 4054 |   177.5 / 198 |   3500.5 / 3825 |
| Request to worker observation (µs) |       3.5 / 8 |         6 / 8 |          7 / 12 |
| Request to reap (µs)               |   1092 / 1376 |     746 / 862 |      915 / 1023 |
| Request to observed cleanup (µs)   | 42037 / 42733 | 42991 / 43417 | 42061.5 / 42551 |

All 69 final 64-frame pairs including warmups recorded the worker observation and a kill attempt. The gap between the two original-fixture columns shows the cost of simulated click dispatch. Neither path estimates human reaction time. The 75 ms desktop status poll still influences observed cleanup. The results establish no deadline or guaranteed cancellation at a particular synthesis frame.

Two additional controls passed on the combined build, each with three warmups and twenty measured attempts. `desktop_exchange_cancel_and_render` holds publication after staging. Its [separate samples](phase406-publication.csv) time click entry and when the waiting test hook saw cancellation. `desktop_exchange_cancel_at_progress` uses the [one-frame variant](phase400-audio.md#render-and-retry), retained separately as `one-frame` in the raw samples. All series checked competing bytes, empty staging, saved XML, clean history and retry PCM. The one-frame retries yielded 192,001 stereo frames. All others yielded 192,064.

The standard worker wake applies across platforms. Windows keeps its existing pipe availability check. Linux and Windows execution, the installed desktop and physical input timing remain unverified here. The [broader audio measurement change](../../changes/measure-desktop-audio-lifecycle/tasks.md) remains open.

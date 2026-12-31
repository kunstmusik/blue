## Scope and ownership

The job owns the cancellation token. An atomic transition from working to cancelled wins exactly once against publication. A bounded notification wakes the worker even when sent just before it waits. The state remains authoritative across compilation, render and sequential Freeze stages. The UI never joins a process. Only the worker owns process retirement and staging cleanup. A successful publication claim still excludes cancellation. Each new job has independent state.

Keep the periodic check for natural completion. Do not shorten the loop into a busy poll, slow synthesis to create a cancellation window or infer the engine position from GUI progress. A wakeup cannot interrupt a blocking OS operation.

## Offline progress delivery

The first wake-only comparison still missed two of twenty original windows. One already had the full reported duration at click entry. Unix offline stdout currently parks for 5 ms on an empty read, allowing a fast render to fill the socket between polls. Use blocking reads for that stream with a 50 ms timeout. Shutdown of a cloned read endpoint interrupts the wait before joining. The timeout allows the reader to recheck cancellation if shutdown fails or an inherited writer stays open. If setup fails, propagate the error and retire the owned process. Keep stderr, live playback, meters and server readers unchanged. Windows continues to use the existing bounded named-pipe availability check. Do not make any platform claim from another system's timings.

## Verification

Test cancellation before and during the wait, publication races, cleanup and fresh retries. Repeat Phase 403 with the same rendered Cancel path and a separate prelocated pointer path. Both dispatch press and release after the first qualifying raw progress report and competing file creation. Preserve every attempt. Measure signed timing relative to the request including reaps without explicit kill attempts. Report progress separately from worker observations and kill attempts. Run serially on the packaged engine with three warmups and twenty measured pairs per variant, without timing gates in ordinary CI.

## UI scope

No visible change. The existing desktop control and publication boundary remain. Historical Electron also stops accepting cancellation at publication in `packages/blue-app/src/main/render-to-disk.ts`. GPUI-specific event dispatch is only exercised by the harness.

## Constitution and license review

Original GPL-3.0-or-later Rust and tests in the existing desktop scope. No new runtime, build or packaging dependencies, Node helper, native service, assets, distribution changes, script permissions or project history changes. Shared standard-library synchronization applies to macOS, Windows and Linux. Distinguish local runtime evidence from unrun platforms.

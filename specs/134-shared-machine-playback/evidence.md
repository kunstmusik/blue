# Spec 134 verification record

Baseline `966fc6306`, macOS arm64, Node 26.13.1, pnpm 12.8.1, CMake 4.5.1, Csound 7.1.0 double (768571d52). Use the [quickstart](quickstart.md) for the stock 7.0/7.1 matrix and Java helper prerequisites.

- Installed with `pnpm install --frozen-lockfile` and built @blue/data and @blue/engine-client successfully.
- Inspected main audition, shared engine handle, preparation and runtime-score codecs. Baseline yields the host before preview. Shared placement qualification omits Machine. These are the failure seams under test.
- Reviewed LICENSING.md, app, data, engine and client package metadata, LICENSE and component notices. Preserve existing file notices and scope new original code to GPL-3.0-or-later app/docs and MIT data/client/native. No copied Java code, added dependencies or new third-party assets. Existing Java and Csound process and runtime boundaries remain unchanged.
- Git ignores include generated outputs, native builds and local environments. Published packages use explicit files allowlists. No other ignore configuration applies to these changes.
## Implementation check on 2026-12-16

Snapshot based on planning commit `86a64af67`. Tested on macOS arm64 with Node 26.13.1 (the CI baseline is 22), pnpm 12.8.1 and stock double Csound 7.0 (`67fc4649e`) and 7.1 (`768571d52`) with matching SDKs and plugins. Used a null audio device, 48 kHz stereo with 64-frame blocks in the desktop integration fixtures. BLUEMAST files are disposable, read as interleaved doubles and removed by the tests. This is sample evidence, not a physical loopback or listening run.

### Story checks

1. `shared-audition.integration.test.ts` covers both lifetimes, cold and warm requests, rejection without interrupting a preview, Stop, natural end and returning to Play. An explicit pause before takeover and a project edit during playback preserve the preview run. Two Piano Rolls four beats apart at 120 BPM produce exactly two attacks separated by 96,000 frames within 64 frames. The project starts from the edited anchor. One host start per case. An independent held input survives Clip takeover, Stop and completion. Existing performance tests cover the mixer return and release path.
2. Cold variable-tempo selection skips an unrelated throwing script. Portable audition tests exercise nested projection, collapsed ancestor selections, silence, processor timing and the selected clock. Shared and ordinary playback use the same isolated selection geometry.
3. Score Machines play both Play-first and Power-first. A future phrase edit advances the applied revision, a malformed change does not, and correction permits audition on the same host. Portable tests cover one evaluation of an active linked script and reuse on reader extension. Host tests isolate Java acquisition and external cancellation, including missing runtime and blocked fallback. Injected Java and external services are not evidence of executing arbitrary user scripts.
4. Audio and Both exercise accepted private preparation and failed replacement. Two linked Audio Instances on different Tracks, offset one beat, produced two attacks per run in Score and preview. The second attack is 24,000 frames after the first within one block. At 512 frames into the overlap the level is 0.25 and the phase channel equals the sum of the two independent ramps. Ordinary render event comparisons live in the data suite. Native grouped-failure, immutable reuse, routing and release checks live in `test_runtime_score_reconciliation.cpp` alongside the stock ordering and budget suites.
5. A 0.25 to 0.75 control edit with an invalid pending body reaches the sounding voice while its four-second phase continues. Invalid Apply preserves the selection and working definition. Corrected Apply succeeds without reopening. Reconciliation tests use exact history state IDs for linked drafts, delayed acknowledgement, undo and redo. Browser tests include the detached host, stale editor response and dismissible recovery. The session owns instrument overlays and live control batches in `shared-machine-reconciliation.ts`. Existing document history continues to own all authored changes.
6. All three modes launch in Clips and Blue Live, with Live input surviving audition. A separate Live-only placement test changes two controls together with an unrelated Machine using the same control IDs. The expected left level changes from 0.3125 to 0.8125 without a phase reset. Portable tests cover one-shot and loop plans, scenes, Repeat and legacy XML. See [research](research.md) for Java comparisons and the older-build Live placement limitation.
7. One hundred successive preview replacements wait for retirement. Final return to the project reports zero preview uses. Unit tests include cancellation while awaiting dependencies, expired or missing receipts, old snapshots, repeated failed close, lease retention, scoped sender cancellation and recovery. Native tests check reuse without consuming another compilation attempt. No timing assertion from these tests establishes a performance qualification.

### Commands and scope

- The [quickstart](quickstart.md) workspace build, app main/preload/renderer builds, API docs, manual build, engine preparation, native workspace validation, renderer theme and typography audits and whitespace checks passed. The workspace run passed with 3,961 data, 196 engine-client, 64 CLI and 7,786 app tests before final hardening. Optional, platform, performance and sidecar suites are gated separately.
- Full Chromium rerun passed 331 tests in 37 files, with 4 skipped. The first run overlapped a data package rebuild and failed to resolve its imports. Standalone native workspace suites passed 27 unit and 38 integration tests.
- Ran the three new integration suites serially with `BLUE_REQUIRE_SHARED_PLAYBACK_TESTS=1` against each matched engine. All 15 passed on each with zero skips. The workflow enforces the suite minima. The 7.1 control test correctly failed on a locally stale sidecar lacking the new control section, then passed on the rebuilt pair.
- Application integration uses the existing performance harness, with shared compatibility and deferred-host coverage split across the coordinator, audition, reconciliation and controller suites. Protocol code is split into `shared-transaction.ts`, `shared-machine-protocol.ts` and matching native headers. No additional audio owner or durable file field was introduced.
- Outstanding release evidence includes interactive desktop listening, matched physical device loopback and controlled baseline/candidate performance on supported desktops. No claim of Windows, Linux or hardware acceptance from a local macOS run. T071/T072 track the remaining manual and device evidence.

## Convergence pass 1

- **T073**. A regression first captured 0.25 instead of 0.375 during the overlap of a sustained 0.125 voice and a second attack after Apply. A dedicated Apply decision now swaps future attack definitions only. The same test captures 0.125, 0.375 and 0.125 before, during and after the overlap. Project and preview clocks stay intact. Native tests also cover a delayed Live attack and an intervening replacement while the previous slot is still leased. Compatible rebindings require the same owner, route and ordered parameter IDs.
- **T074**. A static control batch can update a held private Machine despite an unrelated rejected Score change. The capture verifies 0.25 to 0.75 without phase reset. The rejected generator's name and statement remain visible. A controls-only Apply has no events, no transport mutation and no change in accepted Score revision.
- **T075**. Added one-shot, loop and Return for Score, Audio and Both on the same session. Capture assertions check the end of a one-shot, three loop passes and resumed Score output. CI requires 5 audition, 8 Machine and 7 performance tests. All 20 passed with no skips on each of stock 7.0 and 7.1. The client suite passed 197 tests. The shared audition and reconciliation unit suites passed 14.
- Shared playback compatibility, reader admission and project performance passed 85 cases on 7.1. The separately gated old-engine case passed using a locally built copy of pinned revision `2e83c311536b528ddaaa1a9b1e1fd71c780b7873` and TCP. This verifies the negotiation fallback on macOS.
- During validation, a concurrent freeze fixture disappeared while the mixer manifest test hashed untracked files. Freeze fixtures now use the system temporary directory. The fixture and history rerun passed. The 7.1 metering soak observed a scheduling spike while other builds were running. The timing result from that run is inconclusive. No benchmark thresholds changed.

## Convergence pass 2 and final verification

Rechecked T073–T075 against the updated behavior and regression cases. The second pass identified no further implementation changes. Of 75 tasks, 73 are complete. T071 and T072 remain open for interactive desktop and device qualification.

- The final `pnpm test` run passed 7,796 app, 3,966 data, 197 engine-client and 64 CLI tests. These suites skipped 351, 61, 0 and 7 respectively. Script checks passed 172 with one skip and another 8 with no skips.
- CTest passed all 65 tests on each of Csound 7.0 and 7.1. The separate full 7.1 rerun included the previously affected metering soak. Controlled performance comparisons remain outstanding.
- `pnpm lint`, staged engine preparation and `git diff --check` passed. The local checks used the macOS environment described above.

## Machine table verification on 2026-12-16

Worktree based on `a6416efc2`. The existing macOS arm64 stock Csound 7.0 and 7.1 setups both passed the private voice tests in `RuntimeScoreReconciliationTests`, including concurrent table ownership, rejected unowned writes, fractional and out-of-range indices, and temporary-table reclamation with the startup source still present. CI requires 11 shared Machine cases, 5 audition and 7 performance cases with no skips. The three new startup cases exercise cold audition replacement, Play, Power, compatible Apply and a rejected bank change. Linked Score, Clip and Blue Live use the same owner.

The local `machine_test.blue` contains a Track Audio Machine named `partikkel` with six table declarations, including a sample and a widget-expanded envelope. The instrument rescales the pan table with GEN −24, initializes two indices and reads the result through a local alias. Both Play and Power passed the original offset diagnostic check and the valid-offset playback check on both runtimes. The staged release engine also passed cold audition for both files. The source project remained byte-identical. Its deferred GEN01 offset was 1.9239194 seconds for 12,204 frames at 44,100 Hz. Only the disposable copy changed the offset to zero. Source code and media were kept out of the repository.

The staged engine captured stereo double samples at 44,100 Hz with 64-frame blocks on a null device. All samples were finite. Of 592,512 Play-first frames, 562,086 exceeded an absolute level of 0.000001 on at least one channel. Power-first gave 562,695 of 592,000 and cold audition gave 122,423 of 133,888. Peak levels reached 1.43 and 1.44 in these Play and Power captures at `0dbfs = 1`. The listening preview was attenuated 6 dB during WAV conversion only. This check establishes signal output. Physical monitoring, interactive desktop acceptance and performance qualification remain open under T071 and T072.

The corrected project also transitioned directly from cold audition to Play with one staged engine start. The five focused app suites passed 33 cases with zero skips on each stock runtime. Final `pnpm test` passed 7,806 app, 3,989 data, 197 engine-client and 64 CLI cases, with 354, 61, 0 and 7 skipped respectively. Native unit coverage passed 27 of 27. The data build, API docs, app main build, staged engine, manual, lint and whitespace checks passed. T071 and T072 remain open.

## Machine controls and feedback on 2026-12-16

Compared Java Blue’s `Parameter`, `SoundObjectParameterLine`, `Sound` and `CS6RealtimeRenderService`. The editor follows the directly placed Machine’s local time during Score playback and a matching audition. A linked source can have several independent clocks, so the editor does not infer a single sounding phase for nested or linked placements. The engine keeps each occurrence’s own clock.

Stock Csound 7.0 and the staged 7.1 sidecar each passed 36 focused app cases. In a separate local run, loaded the current `machine_test.blue` without saving it. Play, Power followed by Play and selection audition all exposed four enabled curves. Changed `grainrate` in memory from 200 to 0.5 and back to 200. Stereo master captures fell to silence and recovered in all three runs with one engine start and an unchanged run token. Changing the startup sample offset still required reopening Project Audio and identified `partikkel`. This was a captured-output test without hardware listening.

Chromium verified the dismissible message and subchannel menu in attached and detached editors, including selection and Escape. The local example has no mixer subchannels and its output statement does not read the selector. A separate fixture supplies a mixer return for the routing control test. No project XML changes or external material were incorporated.

## Review regressions on 2026-12-16

Tested the changes based on `863ddf330` on macOS arm64. With stock Csound 7.0 and 7.1, each run passed 23 focused native cases and 47 cases across the five Machine and audition app suites. For 7.0 the loader used `LIBCSOUND_PATH` and the matching `OPCODE7DIR64`. The 7.1 app run used the staged release engine. These tests use synthetic inputs and a null device.

- The native cases cover failed compilation followed by successful channel access, queued Project refresh, duplicate and conflicting decisions, receipt expiry, first audition timing, deferred controls on Stop and near-integer private instrument targets. The failed private compile fixture exercises a recoverable rejection. The existing fatal exit fixtures exercise the teardown path separately.
- A sixteenth unscoped instrument can use a second bank without inheriting its Track. A scoped instrument with a conflicting explicit Master destination is rejected. Compiled label checks allow conditional synthesis after table setup and reject a jump back across the allocation.
- The app cases cover cancellation while opening audio, Play joining preparation with startup tables, delayed adoption and Apply replies, failed close, exact-owner Stop, loop restoration, filtered history and schema changes.
- Six Chromium suites passed 130 cases across shared audition, shared playback, project performance, Clips, Library transfers and the subchannel dropdown. Renderer unit tests also cover paste after a revision change, the standalone preview clock and timeline selection during preparation.
- A synthetic child that emitted a spawn error without a PID or close event rejected the external generator request and left no temporary files or abort listener.

## Follow-up review on 2026-12-16

Tested the changes based on `9f05dbc9d` on macOS arm64. Stock Csound 7.0 and 7.1 each passed 24 focused native cases and 50 tests across the five Machine and audition app suites. The integration tests used synthetic input and a null device.

- Stop restored current channel bindings and skipped obsolete bindings. Native tests staged Live and audition candidates in both orders and checked stale decision replay. A delayed dependency read let Live overtake an audition in the desktop test. The preview kept its public request ID and released its media on retirement of the later native candidate.
- Replacing the audio device during cold preparation preserved the new Always On Score. Targeted cancellation waited for Play or Stop. Cancelling a separate render during preparation or a pending engine start cleaned up that attempt.
- Chromium covered Stop during a pending editor flush. Unit tests covered a missing status reader and zero IDs passed directly to the Machine encoder. A simulated Windows `taskkill` error followed by close caused one fallback kill and left no temporary files.

## Adversarial transport review

On macOS arm64, compared the selection and Stop behavior in Java Blue’s `RealtimeRenderManager` and the Play and Stop handlers in `OSCActions`. The desktop implementation also covers the time spent flushing asynchronous editor patches, releasing the shared device and confirming a native run.

- Chromium reproduced a delayed Play after Stop from idle through both the toolbar and Space. The corrected paths discard that Play and accept the next explicit request. Renderer tests cover the native menu, OSC fresh playback, a pending preview becoming audible, cancellation on a parked host and preservation of the original editor owner.
- Dispatcher tests exercise confirmation, release, rejected replacements, matching cancellation and Score restart during teardown. The engine bridge tests hold compile and START replies open while issuing Stop and check the terminal status.
- A staged-engine test held back the native Play reply after observing the new run on the null audio device. Before the fix, the control log contained no Stop. After the fix, Stop named the admitted run and a fresh native read reported stopped.
- A blocked editor settlement reproduced a late audition after Play. A short simulated Csound Score reproduced an unwanted restart on Stop both before the Play reply and during host replacement. The tests also require a natural loop completion to restart exactly once.
- Chromium also held a local audition at editor settlement while Play waited for a patch. Stop remained clickable and cancelled both requests. Store tests require toolbar, toggle and fresh playback to dispatch after a single flush.
- Renderer tests cover natural preview completion during the flush and a fresh OSC Play following a still-pending toolbar Stop.
- Delayed fresh playback also covers an earlier start, separate audition or return to the Score finishing during the flush. A different editor’s replacement preview keeps ownership.
- F9 and Space tests begin with a participating Score and a pending preview. Both issue Stop before the preview can take over during a delayed edit flush.
- A Clips-only run and a paused Score each retain the requested start when a short preview begins and ends before edits settle.
- A newer toolbar Pause cancels a delayed Score join from Clips and a queued fresh Play on Runtime Score.

### File selector changes

Java Blue at `3ca3f405` expands a non-channel `BSBFileSelector` as a literal path. The shared engine preserves that generation behavior and additionally loads a new immutable GEN01 table on a compatible file choice. A voice keeps the duration computed at initialization and its original waveform for the lifetime of its grains. This avoids repeated file I/O per attack. No user project, recording, Java implementation or new dependency is distributed.

The native integration test commits a file choice through ProjectHistory while instrument text is pending. Captured levels are +0.25 for the held note, −0.25 while the new −0.50 note overlaps, and +0.25 after it ends. Before the fix the overlap was +0.50. A local 44.1 kHz null-device capture using an in-memory copy of `machine_test.blue` confirmed that the original xylophone remained audible during the current pass and a silent replacement took effect at the next loop and on Stop/Play. A missing file left the previous binding intact. Reverting, reselecting and choosing a different stereo recording used one engine start.

### Render range during Machine playback

Java Blue's `TimeBar` applies both endpoints on each drag update. The renderer can deliver multiple moves together. A single history batch with start beats 2, 1 and 0 and end beat 3 previously left `machine_test.blue` at 1–3 while the ruler showed 0–3. The first observed beat after wrap was 1.0055. With ordered scalar updates the same local project committed 0–3, and the first observations on two successive passes were 0.0026 and 0.0067. The automated Machine test exercises both wraps on one powered session. History tests cover the final snapped position, undo, redo, crossing the old end and returning to the original values within a batch.

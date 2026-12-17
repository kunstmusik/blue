# Validation guide — Spec 134

Use this guide after implementation. These are expected results, not recorded passes. Run from the worktree root. Use Node 22, pnpm 12.8.1, JDK 17, Maven, the repository CMake/vcpkg toolchain and matching stock double Csound SDK, CLI, plugins and runtime. See [build bootstrap](../../.github/actions/setup-blue-build/action.yml) and [audio correctness](../../.github/workflows/audio-clip-correctness.yml). Exercise 7.0 and 7.1 in separate environments. Use original fixtures in disposable projects. Enable script execution only for trusted test inputs.

## Prepare and check existing seams

```sh
pnpm install --frozen-lockfile
pnpm --filter @blue/app exec playwright install chromium
pnpm build
pnpm --filter @blue/app engine:prepare
pnpm verify:native-workspace
pnpm --filter @blue/data test src/score/audition-project.test.ts src/score/runtime-score.test.ts src/sound-objects/machine.test.ts src/sound-objects/machine-xml.test.ts src/live/live-object.test.ts src/live/blue-live-trigger.test.ts src/clips/clip-playback.test.ts
pnpm --filter @blue/engine-client test
pnpm --filter @blue/engine-native test
pnpm --filter @blue/engine-native test:integration
pnpm --filter @blue/app test src/main/audition-score-objects.test.ts src/main/project-audio-coordinator.test.ts src/shared/score-machine-history.test.ts src/renderer/tests/machine-editor.test.tsx src/renderer/tests/playback-store.test.ts
pnpm --filter @blue/app test:browser src/renderer/browser/shared-playback.browser.test.tsx src/renderer/browser/project-performance.browser.test.tsx src/renderer/browser/clips-panel.browser.test.tsx
```

Expect accepted and rejected [wire fixtures](contracts/engine.md) to agree across peers. Unit tests must exercise deferred operations without requiring a sidecar. A skipped engine case is missing evidence.

## Run the staged sidecar

Use a POSIX shell or Git Bash. Override TARGET_ID for a cross-built artifact. Run the new suites below once added by the story tasks. Use the pinned old engine in the legacy job of the audio workflow for the legacy-peer case.

```sh
export TARGET_ID="${TARGET_ID:-$(node -p "process.platform+'-'+process.arch")}"
export BLUE_ENGINE_PATH="$(node -p "require('node:path').resolve('native/blue-engine/dist',process.env.TARGET_ID,process.platform==='win32'?'blue-engine.exe':'blue-engine')")"
test -f "$BLUE_ENGINE_PATH" || exit 1
export BLUE_REQUIRE_SHARED_PLAYBACK_TESTS=1
export BLUE_SHARED_TEST_CAPTURE_ROOT="$(node -p "require('node:fs').mkdtempSync(require('node:path').join(require('node:os').tmpdir(),'blue-134-'))")"
pnpm --filter @blue/app test src/main/shared-audition.integration.test.ts src/main/shared-machine.integration.test.ts src/main/shared-machine-performance.integration.test.ts --maxWorkers=1
pnpm --filter @blue/app test src/main/shared-playback-compatibility.integration.test.ts src/main/shared-playback-reader-admission.integration.test.ts src/main/project-performance.integration.test.ts --maxWorkers=1
pnpm --filter @blue/app dev
```

## Scenarios and evidence

1. **US1, SC-001/002/005**. At 120 BPM create two short Piano Rolls starting at beats 8 and 12 on a muted layer. Set project start to 4 and loop on. Add a delay, a sustained keyboard input and a quantized Clip. Audition via Cmd/Ctrl+Shift+A from idle, playing, paused and another preview. Expect two attacks two seconds apart, no stale launch or return, uninterrupted input and wet tail and one host. Repeat under both lifetimes, both startup orders, natural end and Stop. Change the project while auditioning. Play must use the latest valid Score at the chosen anchor. Inspect host IDs, receipts and unchanged selection, range, loop, history and dirty state excluding intentional edits.
2. **Timing**. Repeat on a scaled nested Track object, a parent plus its child, a silent object and a cold selection spanning a tempo change. Place an unselected generator that records execution. Compare ordinary selected rendering with shared isolated output, including leading silence, reader crop and one tail. Expect zero calls to the unselected source. See [generation](contracts/generation.md).
3. **US2, SC-003/004**. Use note text and then each trusted script language to produce a fixed two-note phrase on a SoundLayer and assigned Track. Add, move, remove, undo and redo ahead of the playhead. Verify once-only generation, no missed-attack replay and reuse on seek and reader extension. Deny an active runtime, then disable that source. Only the active case fails.
4. **US3, SC-003**. Overlap linked Instances on two routed Tracks at different offsets with local level ramps. Compare Audio with one automatic note, Both with two self notes and one ordinary note, and empty or retargeted output. Capture deterministic dry stems and release tails in ordinary CSD, shared Score and audition. Compare target, count, onset, curve phase and release to within one processing block, including loop and seek. Use exact event evidence alongside audio.
5. **US4, SC-004**. Hold a note, edit a control, recall a preset, type an audibly different body, Apply, attack again, undo and redo. Check matching voices, original sustained timbre, unchanged curve phase, new attack timbre and history. Try broken code and a changed startup dependency. Verify cause, retry or restart guidance and retained sound in attached and detached windows.
6. **US5, SC-006/007**. Save and reopen all three modes in Live, including a legacy Sound and linked Instance. Trigger once and with Repeat. Launch as one-shot, loop and scene then return to Score. Reject one scene member. An audition must preserve Live and end Clips. Verify current and legacy project, disk, library and BlueShare round trips, unsupported export diagnostics and malformed-input atomicity.
7. **Races and recovery, SC-005**. Inject slow execution, missing media, exhausted slots, a failed second definition, Stop at takeover, a newer request, output change, project replacement, Power off, old engine, lost receipt and failed disposal. Verify no stale sound, retained leases until confirmed release, no second device and a successful retry. Replace 100 times, release all uses and check zero preview leases, bounded cache and stable compilation count for unchanged sounds.

## Handoff

```sh
pnpm --filter @blue/data docs:api
pnpm --filter @blue/app build:main
pnpm --filter @blue/app build:preload
pnpm --filter @blue/app build:renderer
pnpm --filter @blue/app test:browser
pnpm test
pnpm lint
pnpm audit:renderer-theme --check
pnpm audit:renderer-typography
pnpm build
pnpm build:manual
git diff --check
```

Record commit, OS, runtime versions, sample rate, block size, fixture, captures, commands, outcomes and skips. Verify ordinary CI covers the same functional cases, using fake clocks and event counts for races. At normal display size inspect both window types and verify confirmation dismissal. Keep controlled physical loopback/listening under [desktop qualification](../../docs/desktop-audio-qualification.md). For separate diagnostics run `pnpm test:performance`, `pnpm --filter @blue/app test:performance:browser` and `pnpm --filter @blue/app test:performance:engine` on an idle matched desktop per [performance testing](../../docs/performance-testing.md). Compare baseline and candidate with identical device, buffer, power mode and workload. Retain raw samples and report missing, noisy or mismatched runs as inconclusive. Correctness runs do not establish speed or device acceptance.

## Machine tables

1. Run the table compiler, Score and header tests with `pnpm --filter @blue/data test src/blue-data/shared-machine-tables.test.ts src/score/runtime-score.test.ts` and `pnpm --filter @blue/app test src/main/machine-table-media.test.ts src/main/shared-machine-reconciliation.test.ts`.
2. With each matching Csound SDK, library, plugins and staged sidecar, run `RuntimeScoreReconciliationTests` and the three shared audition, Machine and performance app integration suites above. Require all 25 app cases, including independent cold audition, Play-first and Power-first table checks. Confirm failed Apply leaves the active preview sounding.
3. For a local file-backed Machine, use an unmodified project and a disposable copy with a valid sample offset. Keep the recording and instrument identical. Verify a specific offset diagnostic where the start exceeds the known recording length, then verify finite nonzero master samples with the valid offset. Check that edits to the original, baked-in table numbers and changes to ordinary CSD generation are absent.

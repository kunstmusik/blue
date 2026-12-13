# Validate dynamic mixer routing

## CI baseline

This is a validation guide for implementation. No Spec 132 capability is shipped yet. At `3bb23311d`, [stock CI setup](../../.github/actions/setup-stock-csound/action.yml) selects 7.0.0. [Orchestra readiness](../../native/blue-engine/src/csound/StockOrchestraRevision.cpp) checks version 7010. The [audio workflow](https://github.com/kunstmusik/blue/actions/runs/49054256409) reported 83 of 90 Orchestra tests failing on each of Linux, macOS and Windows. All three logged stock 7.0 and an unavailable live layout. The [PR workflow](https://github.com/kunstmusik/blue/actions/runs/49054256397) uses the same installer through [setup-blue-build](../../.github/actions/setup-blue-build/action.yml), including its packaged Orchestra smoke check. All three platforms passed workspace tests, lint, package build, basic smoke and packaged Mixer effect Undo. The [macOS](https://github.com/kunstmusik/blue/actions/runs/49054256397/job/150890306910), [Linux](https://github.com/kunstmusik/blue/actions/runs/49054256397/job/150890306665) and [Windows](https://github.com/kunstmusik/blue/actions/runs/49054256397/job/150890306961) packaged Orchestra checks all reported an unsupported live layout. Linux also reported an Xvfb cleanup error after the assertion.

Establish a matched qualified Orchestra job and retain explicit old-version fallback coverage before relying on combined routing and Apply results. Record actual build and capability evidence. Never count an unavailable layout as a passing Apply test. Rerun every affected suite on the matched build, including the later mixer and shared playback commands skipped after the first failing shell command. The version mismatch explains the unavailable layout. Other failures still need confirmation after the prerequisite is fixed.

## Setup

From the clip-launcher worktree use the [desktop prerequisites](../../README.md) and [native guide](../../native/blue-engine/README.md#building). Install matching stock double Csound, headers, plugins and command-line renderer. Use a clean profile, disposable projects and low monitor volume. Confirm the current runtime version, advertised routing and instance readiness. For instrument Apply use the qualified stereo 7.1 profile at 44.1 or 48 kHz, ksmps 64. Keep a separate 7.0 and older peer for fallback.

```sh
pnpm install --frozen-lockfile
pnpm build
pnpm --filter @blue/app engine:prepare
pnpm verify:native-workspace
csound --version
pnpm --filter @blue/engine-native test
pnpm --filter @blue/engine-native test:integration
```

Select the actual staged binary. In a POSIX shell use `export BLUE_ENGINE_PATH="$PWD/packages/blue-app/.engine-stage/blue-engine"`. On Windows use PowerShell `$env:BLUE_ENGINE_PATH = (Resolve-Path 'packages/blue-app/.engine-stage/blue-engine.exe').Path`. Confirm the file exists. Use equivalent native environment variables for the commands below.

## Reproduce before changing production code

Run the [existing pending-route tests](../../packages/blue-app/src/main/live-orchestra-workflow.integration.test.ts) on the qualified development profile. With mixer enabled and two Orchestra sources playing, add a subchannel. Note the pending routing notice and the missing live return. Existing Apply and the loop should still work. Preserve these expectations on the fallback profile. Capture current static renders, unchanged project XML, old-peer behavior and pre-existing failures.

## Four independent listening checks

1. **Room** Start a dry loop with no returns. Add Room, insert wet ReverbSC, choose Room directly for two Post Sends. Cancel a third Add and check history. Raise one amount from zero and then the other. Listen for the wet return without transient dry doubling. Apply a lead edit during a held note, launch a clip, wrap and Return to Score. Undo and redo through empty Room and back.
2. **Taps and outputs** Open two returns with a known gain effect on the source. Move a Send across it and across the fader. Copy and retarget one, then remove it. Check Pre/Post response, automation, meters, mute and solo. Replace the source output. Confirm only the selected paths remain. Repeat for a Track and in a detached Mixer using the keyboard.
3. **Nested routes** Feed a later return into an earlier one. Attempt feedback via output, disabled Send, paste and move. Check that invalid actions change no history or audio. Exhaust capacity with valid edits, verify pending feedback, change an unrelated effect and Undo back to the audible state.
4. **Lifecycle** Rename a populated bus. Remove it during a long echo, Undo while sounding and after expiry. Reuse its name for a new strip. Check Master references, no duplicate tail and no stale meters. Repeat with a directly named writer. Verify precise pending feedback and unchanged code. Save and reopen the authored project.

Use both lifetimes and Score-only, Clips-only and shared playback. Check main and detached keyboard focus, Escape during preview, audio-off editing, parked audio, project replacement, old peers and independent Blue Live. Log the application revision, profile, first affected frame, last confirmed operation, outcome and evidence location.

## Automated checks after implementation

The routing test names and test switch below are delivered by [tasks](tasks.md). Require explicit execution and no skipped required profiles. Use the full regression commands even when a targeted filter passes.

```sh
pnpm --filter @blue/data test
pnpm --filter @blue/data docs:api
pnpm --filter @blue/engine-client test
pnpm --filter @blue/app test src/main/live-mixer-reconciliation.test.ts src/main/live-mixer-history.integration.test.ts
BLUE_TEST_LIVE_ROUTING=1 BLUE_TEST_LIVE_ORCHESTRA=1 BLUE_REQUIRE_LIVE_ROUTING_TESTS=1 pnpm --filter @blue/app test src/main/live-routing-workflow.integration.test.ts src/main/live-routing-parity.integration.test.ts --maxWorkers=1
pnpm --filter @blue/app test:browser src/renderer/browser/live-routing.browser.test.tsx src/renderer/browser/live-mixer-history.browser.test.tsx src/renderer/browser/mixer-metering.browser.test.tsx
pnpm --filter @blue/app build:main
pnpm --filter @blue/app build:preload
pnpm --filter @blue/app typecheck:renderer
pnpm --filter @blue/app exec tsc -p tsconfig.host-tests.json
pnpm build
pnpm build:manual
pnpm test
pnpm lint
git diff --check
```

Archive [independent comparisons and deliberate mismatches](contracts/parity.md). For controlled device work use the proposed routing selector below with the [mixer measurement runner](../../docs/performance-testing.md#measure-edits-to-a-running-mixer). Set `BLUE_LIVE_MIXER_DEVICE_EVIDENCE_DIR` to a separate absolute evidence directory for each matched profile. Between prepare and verify, collect the packaged paired trials per the [measurement protocol](contracts/parity.md#controlled-measurements).

```sh
export BLUE_LIVE_MIXER_DEVICE_PROFILE=1 BLUE_LIVE_MIXER_ROUTING=1
BLUE_LIVE_MIXER_DEVICE_MODE=prepare pnpm --filter @blue/app test:performance:engine
BLUE_LIVE_MIXER_DEVICE_MODE=verify pnpm --filter @blue/app test:performance:engine
```

Record pass, measured failure, inconclusive setup or collection error by profile. Keep the [existing metering failure](../131-dynamic-orchestra-crud/quickstart.md#local-validation-limits) visible. No previous qualification carries over automatically.

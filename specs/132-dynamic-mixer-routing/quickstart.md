# Validate dynamic mixer routing

## CI baseline

At `ced137f0e` the [stock CI setup](../../.github/actions/setup-stock-csound/action.yml) pins double Csound 7.0.0. The [audio suite](https://github.com/kunstmusik/blue/actions/runs/49105851530) and [packaged checks](https://github.com/kunstmusik/blue/actions/runs/49105851568) passed on Linux, Windows and macOS. The former 7010-only qualification failure has been resolved. These runs establish the pre-routing baseline only.

## Setup

From the clip-launcher worktree use the [desktop prerequisites](../../README.md) and [native guide](../../native/blue-engine/README.md#building). Install matching stock double Csound, headers, plugins and command-line renderer. Use a clean profile, disposable projects and low monitor volume. Confirm the current runtime version, advertised routing and instance readiness. Use the installed Csound 7 capabilities for Apply. Include the stock CI runtime and a local 7.1 build when available. Exercise fallback with a peer lacking the feature. Use 44.1 and 48 kHz stereo at ksmps 64 for reference measurements and include alternate supported layouts for correctness.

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

## Check fixed-routing fallback

Run the [existing pending-route tests](../../packages/blue-app/src/main/live-orchestra-workflow.integration.test.ts) with the routing capability absent. With mixer enabled and two Orchestra sources playing, add a subchannel. Check that routing is shown as pending and that Apply and looping continue. Capture current static renders, unchanged project XML, old-peer behavior and pre-existing failures.

## Four independent listening checks

1. **Room** Start a dry loop with no returns. Add Room, insert wet ReverbSC, choose Room directly for two Post Sends. Cancel a third Add and check history. Raise one amount from zero and then the other. Listen for the wet return without transient dry doubling. Apply a lead edit during a held note, launch a clip, wrap and Return to Score. Undo and redo through empty Room and back.
2. **Taps and outputs** Open two returns with a known gain effect on the source. Move a Send across it and across the fader. Copy and retarget one, then remove it. Check Pre/Post response, automation, meters, mute and solo. Replace the source output. Confirm only the selected paths remain. Repeat for a Track and in a detached Mixer using the keyboard.
3. **Nested routes** Feed a later return into an earlier one. Attempt feedback via output, disabled Send, paste and move. Check that invalid actions change no history or audio. Exhaust capacity with valid edits, verify pending feedback, change an unrelated effect and Undo back to the audible state.
4. **Lifecycle** Rename a populated bus. Remove it during a long echo, then Undo during and after the 10 ms transition. Reuse its name for a new strip. Check that the mix switches promptly, restored effects start fresh, incoming routes fall back to Master and meters stay with the correct strips. Repeat with a directly named writer. Verify precise pending feedback and unchanged code. Save and reopen the authored project.

Use both lifetimes and Score-only, Clips-only and shared playback. Check main and detached keyboard focus, Escape during preview, audio-off editing, parked audio, project replacement, old peers and independent Blue Live. Log the application revision, profile, first affected frame, last confirmed operation, outcome and evidence location.

## Automated checks after implementation

The required routing tests exercise default capability negotiation. `BLUE_REQUIRE_LIVE_ROUTING_TESTS=1` makes missing prerequisites fail the suite. Use the full regression commands even when a targeted filter passes.

```sh
pnpm --filter @blue/data test
pnpm --filter @blue/data docs:api
pnpm --filter @blue/engine-client test
pnpm --filter @blue/app test src/main/live-mixer-reconciliation.test.ts src/main/live-mixer-history.integration.test.ts
BLUE_REQUIRE_LIVE_ROUTING_TESTS=1 pnpm --filter @blue/app test src/main/live-routing-workflow.integration.test.ts src/main/live-routing-parity.integration.test.ts --maxWorkers=1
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

The existing measurement runner exercises effect edits. It does not yet collect the full routing and simultaneous Apply workload required for release qualification. Routing is negotiated automatically.

Archive [independent comparisons and deliberate mismatches](contracts/parity.md). For controlled device work use the [mixer measurement runner](../../docs/performance-testing.md#measure-edits-to-a-running-mixer). Set `BLUE_LIVE_MIXER_DEVICE_EVIDENCE_DIR` to a separate absolute evidence directory for each matched profile. Between prepare and verify, collect the packaged paired trials per the [measurement protocol](contracts/parity.md#controlled-measurements).

```sh
export BLUE_LIVE_MIXER_DEVICE_PROFILE=1
BLUE_LIVE_MIXER_DEVICE_MODE=prepare pnpm --filter @blue/app test:performance:engine
BLUE_LIVE_MIXER_DEVICE_MODE=verify pnpm --filter @blue/app test:performance:engine
```

Record pass, measured failure, inconclusive setup or collection error by profile. Keep the [existing metering failure](../131-dynamic-orchestra-crud/quickstart.md#local-validation-limits) visible. No previous qualification carries over automatically.


## Implementation record

This record captures results before the 10 ms transition policy. Retain it as historical evidence and rerun the applicable comparisons for current builds.

T001 · Baseline `ced137f0e` on codex/clip-launcher, clean checkout. Scope through T034, with routing opt-in for tests. No known failing baseline jobs. Original contributions in the existing data, engine, client and application license scopes. No copied Java implementation, dependency, third-party source or format change.

T002 · Reproduced pending Room and Send edits in both engine lifetimes on the staged macOS arm64 sidecar (SHA-256 `11f05584c7c4dbbdd3071771db9de0863c11baedcb831e22d96aadf5676d7505`, protocol 2, Csound 7.1.0 double, null DAC). Four legacy cases passed. Both capability-required workflow cases failed as expected with routing unavailable before integration. The fixed mixer, shared voice layout and Apply remained active.

T004 · Stock CI verifies matching CLI, shared library, SDK and plugins on the three platforms, builds the sidecar and requires live Orchestra tests in the acoustic workflow. Packaged smoke runs the Orchestra edit script. Retain these checks and the independent legacy playback profile.

### Room MVP through T034

Use the staged sidecar built from this worktree with a matching Csound CLI, SDK, runtime and plugin directory. Run the following from the repository root. Use a peer without the routing capability to check the fixed mixer.

```sh
BLUE_REQUIRE_LIVE_ROUTING_TESTS=1 \
  pnpm --filter @blue/app test src/main/live-routing-workflow.integration.test.ts src/main/live-routing-parity.integration.test.ts --maxWorkers=1
```

- On macOS arm64 with stock double Csound 7.0 and 7.1, the null-device tests exercised the dry start, Room, ReverbSC, two Post Sends, an amount change, Apply, launch, Return and a loop wrap in both engine lifetimes. Always On also reversed the edits through the empty return, waited for the released processor and restored the mix with a fresh meter owner. A saved startup Send retained its binding after another return was added.
- At 48 kHz stereo and 64 frames per block the independent single CSD matched the complete captured master through a finite delay tail and a silent suffix. The test uses a finite delay for exact silence and the workflow separately loads ReverbSC. It covers a −6 dB source, two dry paths, zero and nonzero amounts, disable and restore. Delaying a Send one block, routing it temporarily to Master, moving it before the fader and clearing effect state each broke the match. The [native probe](research.md#native-scheduled-audio-probe) covers the alternate layout and coincident Apply.
- The project history and Chromium tests cover destination-first Add, cancellation, preview rollback, Library insertion, undo/redo, save/reload and both Mixer hosts. The client and native tests share byte fixtures. Main tests exercise declined startup, uncertain publication, stale owners, independent work and delayed meter frames.
- The engine keeps installed control bindings. Newly authored automation for runtime-only owners remains pending until compilation. Broader tap and automation changes start at T035. Full device timing and cross-platform release qualification remain open.

### Room follow-up checks

- T069 checks a 128 MiB routing scratch pool at its exact boundary and one frame past it. A legal larger layout keeps fixed Mixer playback. This budget applies to optional per-strip storage.
- T070 verifies startup slot, incarnation, destination, enabled state and chain ownership before binding. A stale peer or a misplaced token cannot publish a meter or receive a control.
- T071 compares the first enabled block of an initially disabled Send to independently rendered dry and full-gain audio. Its gain starts at one block of the existing 5 ms gate ramp. All 14 focused generation and reference checks passed with stock 7.0. The four sidecar workflow and parity checks passed on each of 7.0 and 7.1.

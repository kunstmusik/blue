## Context

Phase 230k A2 uses the Electron recovery policy in packages/blue-app/src/main/engine-recovery.ts and historical 078 FR-012–018. Every managed GPUI pass starts a private child. There is no shared daemon to restart.

## Goals / Non-Goals

Recover the initial managed Project Play launch only. Do not retry admission, failed CSD, live writes, loop passes, scripts, one-shot playback or renders. Keep separate mixer capability and compilation fallback. No process sweep. Leave independently started launcher and audition sessions alone.

## Decisions

Opt in from the Player worker. The host classifies connection errors before admission and requires confirmed child exit before asking for another attempt. Only the pre-request endpoint startup timeout qualifies for one automatic retry. Keep the prepared program and run generation. Close the recovery window at connection, before the first request. A second failure offers one explicit attempt. Bound the decision wait, observe cancellation and retire on a stale decision. Report static categories and actions with no raw error strings. Preserve normal detailed engine output separately.

## Risks / Trade-offs

The host cannot prove safety after sending a request. Even a timeout there can conceal an applied action. Keep discovery and startup failures separate from ordinary Csound and protocol errors. Revert by dropping the opt-in.

## Electron UI reference

At 6f09a95a9 packages/blue-app/src/main/engine-recovery-dialog.ts shows a native error confirmation with Restart Audio Engine, Show Diagnostics and Cancel in order, then native diagnostics with Close. Use native prompts on macOS, Linux and Windows with system dimensions, typography, theme, icons and keyboard conventions. Add explicit Copy Diagnostics. Target a failed Project Play with default zoom. Keep Close as the default and cancellation action so copying requires an explicit choice.

A matched native sheet comparison on macOS used disposable Electron and GPUI windows at 1200 × 768, 2× display scale, dark appearance, 100% zoom and the same failed engine configuration message. Both sheets were 260 pt wide with one title line, two detail lines and three stacked actions. The Electron error sheet had an alert icon and measured 286 pt high. The unbundled GPUI warning sheet measured 206 pt without the icon, prompting a switch to the equivalent critical alert style. A second GPUI capture with the critical style matched the 260 × 286 pt alert and icon. Matched diagnostics with the same controlled report both wrapped at 260 pt. GPUI used the shorter title Audio Engine Diagnostics and measured 332 pt high versus 298 pt in Electron, with one extra action row for Copy Diagnostics. Button labels and order were checked by source because the backing captures omitted layer text. These were actual native prompts in harnesses, not end-to-end project playback. Verify packaged icons, focus and keyboard behavior separately.

## Constitution and license review

Rechecked Principles IV–VI before and after design. Original GPL-3.0-or-later Rust in blue-host and GPUI. No new runtime, build, packaging or Node dependencies, OS bindings, assets, imports from Electron, license or notice changes. Existing transport adapters provide cancellation and child identity on each supported system.

## Verification notes

On macOS arm64 using portable Rust 1.91.0 and local libzmq 4.3.5, the following five silent tests passed with no devices, scripts from projects, or user projects involved.

```sh
BLUE_ZMQ_LIBRARY=/opt/homebrew/opt/zeromq/lib/libzmq.5.dylib node rust/toolchain.mjs portable test --locked -p blue-host --lib -- startup_recovery private_peer_failure_never --include-ignored
```

- A disposable stalled process recorded first launch, termination and replacement in order. Its replacement scripted peer received one compilation.
- An explicitly restarted, immediately exiting test child failed twice with no third launch or repeated prompt.
- A scripted peer that rejected or failed to reply to COMPILE_ORC received the exact existing command sequence. Even a lost reply after transmission cannot trigger this recovery.
- Two ordinary policy tests exercised each category, automatic and manual attempt limits, dismissal, withdrawal on edit, Stop and stale decisions.

The opt-in follows manual Project Play through ordinary, shared and Score-with-Clips starts. Configuration lookup, transport library loading, executable launch, startup exit and private connection failures can offer a manual retry. Unknown identity, failed reaping, unsupported admission, transport bootstrap protocol errors and all post-connection failures retain existing errors. The restart sheet releases its authority on answer, Stop, edit or a two-minute timeout. Only the same prepared run can resume. No equivalent re-entry is added for independent live launchers, tool grants, standalone CSD, auditions, loop passes, disk renders or Freeze. Existing one-shot ownership and normal server cleanup continue separately. No Windows or Linux runtime or physical device claim.

## Review corrections

Manual transport requests opt in at Score preparation. OSC, tool-triggered Play and automatic launcher fallback have no recovery token. Permission continuations carry the original choice. Output device queries validate exit and sit outside the retryable discovery path, so even an unconfirmed exit cannot launch another query through this policy.

Both native sheets share the project's existing question lease. The Workbench checks competing file, script, draft, Clips and recovery prompts before taking the worker's question. The lease moves with the diagnostics sheet and drops on all exits, including window loss. Prompt replies also require the original Score, run and playback scope.

Electron's nonmodal recovery notice in packages/blue-app/src/renderer/hooks/use-ipc-listeners.ts informs the composer even when Output is hidden. GPUI temporarily changes the existing Playhead card heading to RECOVERING and, after confirmed engine admission, RECOVERED for three seconds. Short windows with no headings use the secondary time slot. Existing card typography, foreground, focus and geometry remain unchanged. The primary clock and compatibility warning row stay visible. No additional popup or row. The host test confirms a single success notification only after admission. Verify the transport state in the desktop tests and check actual zoomed presentation separately.

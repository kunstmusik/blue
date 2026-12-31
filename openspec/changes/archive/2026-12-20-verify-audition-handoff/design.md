## Context

Project Audio and Score audition can compete for the same engine.

## Goals / Non-Goals

Maintain one playback owner when starting or interrupting a selection audition with another project audio request. Verify cancellation during preparation, stop and release through controlled engine checks.

## Electron UI reference

At 82936fce6 see packages/blue-app/src/main/main.ts (5453–5480), packages/blue-app/src/main/ipc/playback-runtime-ipc.ts (61–155) and shared-project-playback.ts (1536–1593). Keep the native “Render selection separately?” prompt and “Temporarily close project audio to render the selection?” detail. Cancel is the safe default. GPUI supports the exclusive fallback for a parked session. Electron also supports shared playback. Test the prompt and ownership with controlled responses. The OS owns its size and colors. The companion Score editor screenshot comparison covers 1200×768 at 100% zoom and 900×650 at 120% on macOS 2×. The native prompt is outside that capture.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Competing playback — When another playback mode owns the project, a handoff must preserve a single performer and retire obsolete responses.

Interrupted audition — When the user stops during preparation or performance, no late preparation may restart playback or retain active voices.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.

## Context

A delayed rejection of a Track draft left earlier changes committed. The existing menu exposes both toolkit and project commands. Score clicks can be lost when pending text prevents preparation.

## Electron UI reference

At 35ee29dfa, packages/blue-app/src/main/application-menu.ts and packages/blue-app/src/renderer/lib/history-scope-router.ts use one Undo and Redo pair scoped by the focused window. Empty local inputs protect project history. The prior macOS dark 1200 × 768 capture of the Scheduled Piano Roll study at 100% zoom shows transport above the Score controls, timing rows, fixed layer headers and the lane canvas. Recheck display scale in the matched comparison. packages/blue-app/src/renderer/components/workbench/panels/orchestra/SplitPane.tsx supplies a centered 40 px grip on a 12 px strip, accent hover and focus outline. Keep Kit docking separate from internal editor splits. Preserve Blue's scalable geometry and existing icons.

## Goals / Non-Goals

Provide predictable editing and retained drafts. No XML changes or replacement of the dock layout system.

## Decisions

- Prepare the full multi-buffer change before publication. Use one reversible entry and preserve successful publication on a later disk conflict.
- Keep focus and input history local to each frame. A single visible command targets one history. Distinguish pending, composing and empty input.
- Validate pending text before authoring a new Score edit. Preserve document identity, revision and geometry checks on captured gestures. Never silently discard rejected edits or replay a stale pointer operation.
- Reuse internal divider presentation and resize policies where shared. Editors own constraints, invalidation and saved extent. Preserve keyboard resize, release and cancellation when focus, zoom or host changes.

## Risks / Trade-offs

Compound changes may cost an extra copy. Keep the ordinary single-edit path inexpensive. Test saved states, active-pass reconciliation, cancellation and stale targets. A view-only layout change must preserve history.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later desktop scope. No new runtime, build or packaging dependencies, platform services, assets, borrowed code or license changes. Keep project history and host boundaries intact.

## Visual follow-up

On macOS at 2× scale, the matched 150% capture exposed a clipped Kit tab strip above the Mixer and Output rail. Keep the editor registered with a remembered origin and remove its otherwise empty dock when constructing the default layout. Restored user layouts still own their dock choices.

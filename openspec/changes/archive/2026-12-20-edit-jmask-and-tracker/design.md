## Context

Author supported generator parameters and tracker grids without rewriting unknown or legacy content.

## Goals / Non-Goals

Support direct creation, JMask parameters and Tracker tracks, steps and cell changes through typed history. Compare the editor controls with Electron and verify selection, validation and cancellation. Check native and WASM operation behavior, XML reload and generation of a supported example. Preserve release defaults and unrelated editors.

## Electron UI reference

Compared `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/JMaskEditor.tsx` at `53a24fc20`. Compare on macOS, dark theme at 2×, 1200×768 at 100% and 900×650 at 120% zoom. Matched dark captures of a JMask and Tracker from smoke-test.blue show ordered parameter rows with generator choices below the seed and mode controls. TrackerObjectEditor has a Track action, step count, steps per beat and an empty grid with instructions. Test is separate from editing.

## Decisions

Extend typed score editing for the supported deterministic JMask and Tracker model. Keep unsupported generator and modifier families explicit. Preserve existing custom values, ordered cells and track configuration outside the current edit. Scope editor drafts to a single placement and revision.

## Risks / Trade-offs

Delayed work must not outlive its owner. Exercise failure, replacement and cancellation with deterministic fixtures and distinguish physical or external checks.

## Constitution and license review

Original Rust in the existing component license scopes. No new dependencies, Node launches, services or packaged JavaScript. Compare the maintained Electron sources and retain component notices. Keep host operations outside the portable model and apply durable project edits through history.

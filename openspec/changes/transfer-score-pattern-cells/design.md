## Context and decisions

Phase 201b. Composers need to reuse a pattern cell without duplicating the source object or replacing a SoundObject clipboard.

Depend on Phase 201a. Keep an immutable relative shape in the project window session, separate from system text, Score objects and PatternObject rows. Start with Electron’s single active cell copy. Exercise multi-offset mapping through a fixture, without adding a marquee. Resolve row offsets in current group order. Skip missing destination rows and malformed offsets as the reference mapper does, deduplicate destinations and reject unsafe arithmetic. Submit the mapped active writes to Phase 201a validation. Never turn a rejected target key into a clipped partial write.

In workbench/timeline bind context and keyboard dispatch to a valid cell and frame. Revalidate project, revision, navigation, row, cell and clipboard on invocation. Copy is transient. Publish a cut shape only after the clear succeeds. Preserve clipboard across undo in the same session and discard on project replacement. Properties opens the row source via the same typed editor target as the PatternLayerHeader.tsx Edit Sound Object command, on active and empty cells alike. Show unsupported editor limits explicitly and defer those editors individually without falling back to another same-name source. Never treat occurrences as independent placements. Dismissal, stale replies and rejected draft handoff do nothing.

## Electron UI reference

Inspect packages/blue-app/src/renderer/components/workbench/panels/ScorePanel.tsx at 324a652b6. Relative references below use the panels directory or the named package source root.

ScorePanel.tsx and score/layer-groups/PatternsLayerGroupCanvas.tsx with patterns-clipboard-utils.ts. Compare renderer/tests/patterns-layer-group-canvas.test.tsx and shared/patterns-layer-group-canvas.test.ts. Order Cut, Copy, Paste, Delete, separator, Properties.

The [Score panel audit](../../specs/desktop-workbench/panel-review.md) at ecbd0b403 records aligned beat starts, header column and row spacing, with transport wrapping in the constrained view. That resting view cannot verify this interaction. Before implementation capture the running dark Electron Score on macOS at 1200 × 768, 100% and 900 × 650, 120%, scale 2. Start with a disposable rust/fixtures/sine.blue copy, add the rows in task 1.1 and record exact state and revision. Match GPUI with the same inputs. Use Body 13/16 regular, 28–32 unit menu rows, semantic menu and focus colors, keyboard traversal and explicit disabled states. Retain Blue’s compact toolbar. Record deviations and distinguish headless checks from native input on macOS, Linux and Windows.

## Constitution and license review

Original GPL-3.0-or-later Rust and GPUI work under LICENSING.md. Electron provides behavioral and visual references only. Retain existing MIT notices. No incorporated source, assets, runtime, build or packaging dependencies, Node services, native bindings or permission changes. Keep .blue canonical, portable calculations host-neutral and execution opt-in. Publish durable changes through typed ProjectDocument operations and ProjectHistory after Workbench settles competing drafts. Preserve opaque inverses, revision checks and playback reconciliation. Reuse the existing portable contract. Recheck these boundaries after implementation.

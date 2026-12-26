## Scope and ownership

At 98d7ce1a4, `apps/blue-gpui/src/workbench/files_test.rs` covers the smaller Welcome sequence. `apps/blue-gpui/src/workbench/offline/tests/authoring.rs` uses direct project operations for structure, notes, pattern and maps. Preserve those controls. Add an ordinary deterministic input regression beside the latter, sharing the same input sequence with a later opt-in engine run. Keep the temporary directory and reopened window alive for that caller. Never inject the expected document into the app.

Use a disposable profile, isolated Recents and fresh paths. Start at the rendered Welcome button. Exercise menus, keyboard, text entry, pointer gestures and visible confirmation controls. Record simulated events separately from physical use. A direct action dispatch may isolate a failure but does not prove the menu or key binding. Simulated picker responses cover application handling only. Do not set a field through a model API, dispatch a typed project edit, import XML or silently replace a blocked gesture.

Editors own drafts and transient selection. Workbench routes edits to ProjectEditor and ProjectHistory. Read projections only for verification. Check identities within a session through reordering and history. After reopen compare semantic targets, event values and ordering, never process-local keys. Use actual Save, Close Project and Welcome reopen routes. Exercise picker cancellation before successful publication and verify the unsaved project stays dirty and intact. A failed transition must not advance the test by opening an unrelated window.

## Composition and checkpoints

Use two new GenericInstruments with distinct assignments and short deterministic tones. Follow the Phase 109 pitch and rhythm plan where available. Put two distinct notes in a PianoRoll inside a nested PolyObject and a short PatternObject on a sibling layer using the other assignment. Retain rests suitable for later silence checks. Record the actual template, pitches, positions, durations, pattern steps and bounds. Use 120 to 60 BPM at beat 2 and 3/4 to 7/8 at bar 2. Record any control limitation before adjusting the plan.

Reorder a group and a populated layer. Verify note and layer changes independently through Undo and Redo. Check that the correct nested editor and assignment remain reachable. Save, make a durable edit, undo to clean, close and reopen that file. Compare the persisted project, maps, order and generated realtime and disk events against the authored inputs. Preserve the exact saved input or a reproducible recipe and digest for the next check.

## UI scope

No visible change. This slice tests existing controls. If a defect requires a visible fix, capture the running reference and scope the fix before implementation. Keep the blocked step open through its retest.

Use `packages/blue-app/src/renderer/components/workbench/WorkbenchShell.tsx`, `packages/blue-app/src/renderer/components/workbench/panels/ScorePanel.tsx` and the PianoRoll and PatternObject editors as the Electron references. Compare dark 1200 × 768 at 100% and 900 × 650 at 120% with matched display scale, viewport, project and state. Record revisions and observed limits, including nested insertion separately from dragging an existing note.

## Relationship to existing checks

[Phase 211a](../../specs/desktop-workbench/evidence.md#phase-211a-authored-composition-exchange) in `exchange-authored-composition` task 1.5 owns the additional interactive exchange checks on its BSB, automation and media study. [Phase 211b](../../specs/desktop-workbench/evidence.md#phase-211b-exchanged-composition-audio) in `compare-exchanged-composition-audio` owns that study’s remaining transport and progress comparisons. Reuse observations only when the input and step match. A fixed-tempo control cannot stand in for the authored tempo change. Phase 251b continues from this helper’s reopened session for Play, Stop, replay, measured WAV and safe cancellation on the same composition. Do not inject a substitute session, file or document between the two halves. Do not reuse Electron’s direct output cancellation behavior.

## Constitution and license review

Original GPL-3.0-or-later desktop tests and documentation within Blue under LICENSING.md. Reuse existing Blue test patterns and disposable inputs. No imported material, inventory or notice changes. No new runtime, build or packaging dependencies, Node requirements, helper responsibilities or native integrations. Preserve the canonical project, history and publication boundaries. No engine, script or device access in ordinary checks. Keep later audio opt-in on the private managed server with isolated output. Distinguish simulated checks from macOS, Linux and Windows native interaction.

## Scope and ownership

At 98d7ce1a4, `apps/blue-gpui/src/workbench/files_test.rs` covers the smaller Welcome sequence. `apps/blue-gpui/src/workbench/offline/tests/authoring.rs` uses direct project operations for structure, notes, pattern and maps. Preserve those controls. Add an ordinary deterministic input regression beside the latter, sharing the same input sequence with a later opt-in engine run. Keep the temporary directory and reopened window alive for that caller. Never inject the expected document into the app.

Use a disposable profile, isolated Recents and fresh paths. Start at the rendered Welcome button. Exercise menus, keyboard, text entry, pointer gestures and visible confirmation controls. Record simulated events separately from physical use. A direct action dispatch may isolate a failure but does not prove the menu or key binding. Simulated picker responses cover application handling only. Do not set a field through a model API, dispatch a typed project edit, import XML or silently replace a blocked gesture.

Editors own drafts and transient selection. Workbench routes edits to ProjectEditor and ProjectHistory. Read projections only for verification. Check identities within a session through reordering and history. After reopen compare semantic targets, event values and ordering, never process-local keys. Use actual Save, Close Project and Welcome reopen routes. Exercise picker cancellation before successful publication and verify the unsaved project stays dirty and intact. A failed transition must not advance the test by opening an unrelated window.

## Composition and checkpoints

Use two new GenericInstruments with distinct assignments and short deterministic tones. Follow the Phase 109 pitch and rhythm plan where available. Put two distinct notes in a PianoRoll inside a nested PolyObject and a short PatternObject on a sibling layer using the other assignment. Retain rests suitable for later silence checks. Record the actual template, pitches, positions, durations, pattern steps and bounds. Use 120 to 60 BPM at beat 2 and 3/4 to 7/8 at bar 2. Record any control limitation before adjusting the plan.

Reorder a group and a populated layer. Verify note and layer changes independently through Undo and Redo. Check that the correct nested editor and assignment remain reachable. Save, make a durable edit, undo to clean, close and reopen that file. Compare the persisted project, maps, order and generated realtime and disk events against the authored inputs. Preserve the exact saved input or a reproducible recipe and digest for the next check.

## Electron UI reference

The running reference at 92d8cc222 supplied 18 offline captures per size, including the PolyObject properties view. Preserve the layout of the existing controls. Scope any defect to the blocked step and compare the running reference before integration. Keep the blocked step open through its retest.

Use `packages/blue-app/src/renderer/components/workbench/WorkbenchShell.tsx`, `packages/blue-app/src/renderer/components/workbench/panels/ScorePanel.tsx` and the PianoRoll and PatternObject editors as the Electron references. Compare dark 1200 × 768 at 100% and 900 × 650 at 120% with matched display scale, viewport, project and state. Record revisions and observed limits, including nested insertion separately from dragging an existing note.

## Relationship to existing checks

[Phase 211a](../../specs/desktop-workbench/evidence.md#phase-211a-authored-composition-exchange) in `exchange-authored-composition` task 1.5 owns the additional interactive exchange checks on its BSB, automation and media study. [Phase 211b](../../specs/desktop-workbench/evidence.md#phase-211b-exchanged-composition-audio) in `compare-exchanged-composition-audio` owns that study’s remaining transport and progress comparisons. Reuse observations only when the input and step match. A fixed-tempo control cannot stand in for the authored tempo change. Phase 251b continues from this helper’s reopened session for Play, Stop, replay, measured WAV and safe cancellation on the same composition. Do not inject a substitute session, file or document between the two halves. Do not reuse Electron’s direct output cancellation behavior.

## Constitution and license review

Original GPL-3.0-or-later desktop tests and documentation within Blue under LICENSING.md. Reuse existing Blue test patterns and disposable inputs. No imported material, inventory or notice changes. No new runtime, build or packaging dependencies, Node requirements, helper responsibilities or native integrations. Preserve the canonical project, history and publication boundaries. No engine, script or device access in ordinary checks. Keep later audio opt-in on the private managed server with isolated output. Distinguish simulated checks from macOS, Linux and Windows native interaction.

## Electron interaction baseline

The comparison used disposable offline profiles on macOS in dark mode at 2×, at 1200 × 768 with 100% zoom and 900 × 650 with 120%. The eight reviewed source files matched 92d8cc222. Other export files differed. The actual main and renderer SHA-256 prefixes were `c5d7460d40eb` and `e180e7542cf5`. Playwright drove the running Electron UI with simulated input, collecting 18 views per size. This comparison did not start an engine.

From Welcome choose New Project, open Orchestra and enter two assignments and their instrument bodies. Add and reorder a group, create a second layer and set tempo to 120 with a change to 60 at beat 2. Change the meter from 3/4 to 7/8 at bar 2. Place the four-beat PolyObject at beat zero. Its properties did not expose the GPUI Time Behavior choice. Inside the group the Add SoundObject → PianoRoll command dismissed without a visible placement at either size. The before and after PNGs matched byte-for-byte within each run and re-entry from Root still showed an empty lane. This is the first blocked comparison for note editing. The cause was not established.

Independently a sibling PatternObject layer moved up and the Edit menu's Undo and Redo restored and reversed the visible order. Properties showed “No properties available” after Redo. No equivalent pattern-step editing, save, reopen, physical interaction or sound claim. Keep exchange-authored-composition task 1.5 separate.

## Property menu correction

The first run left Scale selected. At 1300 × 920 with a 166 × 26 Time Behavior field, the Kit button's measured accessible bounds covered only 67 × 24 at the left. Clicking the field center did nothing. Clicking 15 logical pixels from its left edge opened the menu and let the same simulation complete. At both reference sizes the restored GPUI Score Object Properties view showed the complete dropdown frame. Electron's Score Object Properties for a PolyObject omitted Time Behavior. Retain Blue's existing choice, field frame, right chevron and keyboard behavior. Stretch the trigger's wrapper inside that frame. Verify the left, middle and chevron for Time Behavior, Start Time format and Subjective Duration format, cancellation and read-only behavior. Do not change serialized data or add a second click target.

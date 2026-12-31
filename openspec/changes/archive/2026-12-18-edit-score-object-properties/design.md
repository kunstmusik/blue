## Electron UI reference

At revision `ec371392a`, inspected `packages/blue-app/src/renderer/components/workbench/panels/ScoreObjectPropertiesPanel.tsx`, `packages/blue-app/src/renderer/components/workbench/panels/score-object/ScoreObjectPropertiesForm.tsx`, the PolyObject editor and `packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/ScoreTimeCanvas.tsx`. The macOS screenshot uses a 1200 × 800 logical window, 2× scale, 100% zoom and dark theme. Open the Phase 21 disposable project, select the first Sine Melody, and show Score Object Properties. Electron puts name, start, subjective duration, end, color, behavior and repeat fields in that order in the right dock. Labels are right-aligned, controls compact, dark with muted outlines. The selected bar stays visible. Single click inspects a PolyObject and double-click opens its nested timeline.

Keep the existing Kit dock with enough width for the fields. Omit the unimplemented note processor editor. Preserve the established editor, details and text focus flow for single GenericScore selection and keep groups separate from score text targets. Compare a matched GPUI capture before delivery.

## Ownership and behavior

A revision-bound stable placement key selects a placed GenericScore or PolyObject. Limit the initial inspector to these two families on sound layers and tracks including their local children. Root containers, pattern sources, library references and instances keep their existing paths. The query and patch APIs are additive. Preserve the original authored unit on no-op, retain the exact previous coordinate for undo, apply first-meter musical duration rules and normalize a newly chosen color. Use typed time behavior, enable and disable repeat explicitly and preserve dormant values. Use the existing timing map for parsing, conversion and display. Verify XML, playback invalidation and CSD apart from one another.

Workbench owns the explicit dock handle and coordinates publication with selection, pending text, save, undo, redo and replacement. The view owns local edits and popovers. Reject late completion after a switch and keep incomplete edits out of the document. Preserve the identity of an enclosing PolyObject across changes to its children. Verify that navigating inward, making structural edits and returning leaves the parent editable. Only the final accepted value creates history.

## Timing and group behavior

Use the 310 logical pixel reference dock width for the comparison. SMPTE is a display choice per control. Store an edited frame as the first millisecond in that frame using TIME. An unchanged value retains its original coordinate. Enabling a repeat point copies duration, zero clears the point and changing away from repeat retains the dormant value.

Electron's `snapshot-score-editor.ts` and `patch-score-objects.ts` restrict the time behavior and repeat controls to AbstractSoundObject. Its PolyObject extends an array. Expose these fields for placed groups in Rust because the TypeScript PolyObject model supports those methods and the XML and generation comparisons cover them. Keep note processors for a later editor.

## Constitution and license review

Original GPL-3.0-or-later Rust and desktop code using existing dependencies. Electron and the TypeScript data model are behavioral references under their existing licenses. Java Blue revision `3ca3f40579` confirms historic timing and repeat representation. Keep existing notices and release defaults. No new dependency, asset, migration or host permission.

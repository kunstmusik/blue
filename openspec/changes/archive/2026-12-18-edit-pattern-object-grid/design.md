## Electron UI reference

At revision `17e923f1c`, use `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/PatternObjectEditor.tsx` and the score object editor panel as the reference. The macOS screenshot is a 1200 × 800 logical window, 2× scale, 100% zoom and dark theme. Use the disposable three-layer example from Phase 21 with a four-beat, four-subdivision Pattern C in place of the first Sine Melody. Select it with Pulse, muted Bass, Chords and Melody visible in that order. Open Score Object Editor and the 310 logical pixel properties dock. Compare the same GPUI state before delivery.

Electron shows beats, subdivisions and step count above a fixed row header and mute column. A beat ruler lines up with a 20 logical pixel grid. Dark alternating backgrounds and pale blue active steps distinguish timing. Row selection shows its name and Csound text below the grid. Use the existing theme and rem scaling with clipped, synchronized scrolling. Leave dimensions, row text and score as read-only for this first edit. Row topology, the separate Test action and generation by external hosts remain out of scope. Do not introduce inactive buttons.

## Ownership and behavior

Use document, revision and the opaque placement key for every edit. Query only direct placements on supported sound layers or tracks, including nested PolyObjects. Preserve shared references and reject instances and pattern layer group sources. Reuse the common properties API for a placed PatternObject. ProjectDocument validates every coordinate before writing, deduplicates and retains only changed steps in the inverse. A paint stroke or mute uses one prepared project operation. No changes to XML, row order, solo or inactive data. Invalid and unchanged edits must preserve existing history.

The project editor binds the selected pattern and publishes through the same history and playback invalidation as other project edits. Keep the GenericScore editor alive and protect pending text. The pattern view owns row choice, focus, scrolling and the temporary paint preview. The initial step determines the value to paint. A valid release consumes the gesture before publication. Escape, lost focus or button, outside release, geometry change, scrolling, selection or revision change cancel the draft. Clip work to visible rows and columns even for large declared dimensions.

Compare edited XML, reload and realtime and disk CSD on `examples/soundObjects/patternObject.blue` with live TypeScript and both WASM hosts. Check no-op, malformed input, history, focus, stale requests, playback cancellation, visual layout and release behavior. Roll back by reverting the additive editor and query changes together. Existing projects retain their file format.

## Delivery decisions

Use the same dock for patterns in projects without a GenericScore. This does not enable writable GenericScore text. The placed grid requires an editable document. A stroke interpolates between pointer samples and commits once on release. Electron updates each sampled step immediately. Batching allows cancellation and avoids multiple undo steps for the same drag. Preserve the live reference's resulting step values.

Keep the visible labels and grid aligned by sharing a clipped viewport. A scrollable minimum size at high zoom keeps room for a complete step. Bind buttons to placement and revision, and validate the displayed frame before starting a gesture. Settle inline renames before a pattern change and field edits before navigation. A previous press must not edit newly selected data or destroy redo.

## Constitution and license review

Original GPL-3.0-or-later Rust and desktop code in existing scopes. Electron and the portable TypeScript model are behavioral references. The bundled project is read in place for parity. Keep existing notices, dependencies, runtime boundaries and release jobs. No imported material, asset, new license, migration or permission.

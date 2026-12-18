## Context

The reference is Electron at `414821b75`. In `packages/blue-app/src/renderer/components/workbench/panels/score/`, use `ColumnHeader.tsx` for ticks, `useScoreWheelZoom.ts` for scale, `ScoreOverlayLines.tsx` for range colors and the renderer stylesheet for theme tokens. A 1200-wide Retina capture with primary BBT and secondary TIME showed 20-pixel rows, 100 pixels per beat, half-height ticks for beats within a measure and no range paint on the secondary row.

## Goals / Non-Goals

Display both ruler rows at authored scale and align range gestures with the score. Leave marker, tempo and meter lanes, configuration dialogs, permanent zoom edits, and the rest of the dock redesign to their own changes. Continue showing local beats in nested views, where the project tempo is not the editor timeline.

## Decisions

- The document owns the enabled flag, units, initial magnification, normalized meter positions, SMPTE rate and project tempo. Expose read-only queries on the Rust transport without changing serialized or WASM contracts. Never derive ticks from playback-only tempo statements.
- The desktop computes a bounded set of ticks in unscaled coordinates. Use the same axis for ticks, placements, snap, range hit tests and follow. Keep the existing bounded fallback for unusually long or negative spans to prevent unsafe layout sizes. Magnifying the app scales painting and hit targets together.
- Match Electron's `snap-grid-utils.ts` for project range snapping. BAR and AUTO follow the meter map and prefer the earlier point on ties. FRAME uses the project clock to account for tempo ramps.
- Timeline owns one range preview. Only a primary press in an editable root view begins a gesture. Release commits through existing history, while Escape, blur, lost capture, scale or revision changes discard it. The secondary row is passive and has no range or playhead paint. No other state is persisted.

## Risks / Trade-offs

Check large spans, tiny tick intervals, fractional app scales, tempo ramps, meter changes and samples. Validate the same project side by side in the desktop apps and compare representative tick values with Electron. Keep the current local zoom controls and layer presentation while those editors await their own parity work.

## Constitution and license review

The affected GPUI and model code and the Electron renderer reference are Blue GPL-3.0-or-later. Retain the existing MIT data notice. No new dependencies, artwork, cross-scope source imports or changes to XML, script permissions or history ownership.

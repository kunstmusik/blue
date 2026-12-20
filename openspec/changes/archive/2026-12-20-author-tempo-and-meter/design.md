## Context

A composer can load tempo and meter events but needs to create and revise them before audition and render.

## Goals / Non-Goals

Add reversible project timing edits and the Score controls for tempo and meter. Preserve object beat positions on meter edits, apply performed timing on tempo edits and refresh ruler and transport projections. Keep live schedule replacement separate.

## Electron UI reference

Use `packages/blue-app/src/renderer/components/workbench/panels/score/TempoLineView.tsx` at `16755443e`, particularly TempoLineView.tsx, TempoMapEditorDialog.tsx, MeterRegionBar.tsx and MeterMapEditorDialog.tsx. Compare Electron screenshots with GPUI at 1200×768 and 900×650 with 120% zoom. Check the native menu, numeric entry, cancel, scrolling and snap.

## Decisions

The document validates a detached candidate against the captured document and revision. Follow `packages/blue-app/src/shared/project-editor/patch-score-time.ts` for beat-preserving changes. Keep authored time bases and exact undo. The view owns draft text and pointer previews. A confirm or completed gesture publishes one reversible command. Invalidate runtime plans on timing changes.

## Risks / Trade-offs

Re-encoding bar-relative durations can round or move nested placements. Exercise mixed meter, protected initial entries and unsupported inputs. Rejected or cancelled drafts leave the project and redo intact. Measure onset times after reopening the project.

## Constitution and license review

Use original implementations within the existing Rust and GPUI license scopes. Use Electron as the behavior and visual reference. No copied third-party assets, dependency, notices or distribution changes. Keep canonical XML, typed document history and independent portable and desktop builds.

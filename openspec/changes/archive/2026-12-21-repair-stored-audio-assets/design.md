## Electron UI reference

Compare `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/AudioClipWaveformEditor.tsx`, `AudioClipScoreObjectEditor.tsx` and `packages/blue-app/src/main/missing-audio-assets.ts` at `bacd7e5cc`. Capture and compare the waveform ruler at matched zoom and with a stable clip source. The existing Missing Audio Assets modal shows authored paths. GPUI extends its scan to Frozen and shared definitions beyond Electron’s current traversal.

## Design

Keep the shared project library inside project history and the separate SQLite user libraries outside it. Repair a Frozen output only with the stored channel count, and traverse its saved original so the XML retains the repaired path. This keeps the existing Unfreeze eligibility for supported original object types. Publish one validated transaction and preserve stable identities. Waveform beat display is local view state and starts at the source in point using the committed calibration. The selected waveform owns a local drag preview. Release submits one typed edit on the sample grid while the document revision, frame, focus and plot still match. Escape, loss of focus, layout invalidation and competing edits discard the preview. Only explicitly bounded excerpts expose handles.

## Constitution and license review

Original code and tests in the existing desktop and portable scopes. No new dependencies, production Node use or bundled assets.

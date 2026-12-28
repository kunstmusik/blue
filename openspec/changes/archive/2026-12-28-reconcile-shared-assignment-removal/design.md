## Context

Compare Electron packages/blue-app/src/main/live-orchestra-reconciliation.ts and the scheduled desktop ownership path. The live graph can hold old releases after an authored row disappears.

## Decisions

Only reconcile a verified change to an admitted identity in a supported fixed layout. Use the existing worker and cancellation boundary. The newest intended state must survive late acknowledgments and supersession. Preserve independent waiting edits and refuse ambiguous number reuse. Keep the last confirmed source separate from pending editor text and protect releases through Master.

## Risks and verification

Exercise the real project history, cancellation, parked replay, refusal and Undo using stable identities. Check held and later attacks against paced silent playback with a second voice. Distinguish simulated checks, real silent engine captures and any unavailable hardware or platform evidence.

## Electron UI reference

Compare Electron at de98c60a3 in packages/blue-app/src/renderer/components/workbench/panels/orchestra/InstrumentEditorPanel.tsx and the existing Arrangement controls. Use the matched Orchestra captures from Phase 316c for the unchanged interface. Verify runtime behavior independently.

## Constitution and license review

Original Rust and tests under existing terms. No new dependencies, assets, native services or grants.

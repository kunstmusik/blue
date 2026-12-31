## Context

Electron packages/blue-app/src/main/live-orchestra-reconciliation.ts and the Orchestra editor separate authored source from the running body. Preserve the Rust explicit Apply behavior already supported on scheduled Score.

## Decisions

Reuse the existing status vocabulary, command path and source validation. The shared run owns any pending edit, cancellation and acknowledged source. The worker alone publishes a candidate through the admitted host. Keep publication separate from project history and do not retry edits on a new run. Reject stale targets and uncertain outcomes without silently replaying an operation. Only attempt fallback after a definite startup refusal before performance. Keep metering, the current Clip sequence and audio device safeguards intact.

## Risks and verification

Cover pending edits, Undo, explicit rejection, stop and replay, and stale callbacks against the owning run. Prove a held voice and subsequent attack in silent capture. Exercise retained routing and check no toolbar or focus changes. Keep unsupported layouts and physical evidence explicit.

## Electron UI reference

Use the Electron Orchestra header at de98c60a3 as the capture baseline for comparison with the existing Apply to Audio header and indicator. Reference packages/blue-app/src/renderer/components/workbench/panels/orchestra/InstrumentEditorPanel.tsx and packages/blue-app/src/renderer/components/workbench/panels/orchestra/use-live-orchestra-apply.tsx. Verify unchanged controls and keyboard behavior.

## Constitution and license review

Original code under existing terms. No new asset, permission, dependency or native platform service.

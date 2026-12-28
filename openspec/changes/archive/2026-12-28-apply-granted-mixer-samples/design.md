## Context

The host accepts the qualified recording for a dry ordinary stereo Score. Only the desktop knows which project and playback run own an audio grant. Electron's live-mixer-playback.integration.test.ts checks a missing file followed by a valid insertion.

## Decisions

Carry only explicit audio authority and search hints from the owning project to its ordinary worker. Keep the grant token and run cancellation, with no fallback to the working directory. Prepare outside UI and queue locks for an eligible insertion, and check the revision before handing both request and capture to the session. Do not recapture on an unrelated edit or a protective gate. Save As, replacement, stop and revocation invalidate pending work. Use the existing Mixer feedback path with actionable failure text. The user can undo to the dry rack and retry. The reader keeps playing its frozen copy until removed or stopped.

## Electron UI reference

The Phase 305h matched dark Mixer captures at 21a91d830 use packages/blue-app/src/renderer/components/workbench/panels/MixerPanel.tsx. On macOS 2×, mixer-insert-study.blue at 1440 × 900 and 100% zoom and 900 × 650 and 120% zoom showed settings, a single amber warning line and the channel strips with Master last. Preserve GPUI's existing Callout 12/15 warning slot and group headings, row dimensions, icons, focus and enabled states. No new control, popup or focus transfer. Compare the existing matched captures for warning placement. Distinguish a simulated warning from actual sample delivery.

## Risks and verification

Use separate grants with the same relative name, stale and denied requests and a controlled silent child. Check history, correction, cancellation and stable playback. Loading XML cannot grant access. Keep shared, looping and other layouts outside this change. Roll back by leaving ordinary delivery on the ungranted path.

## Constitution and license review

Existing desktop and host contracts, original Rust and synthetic test data. No new asset, OS integration, dependency or packaging change.

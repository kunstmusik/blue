## Context

At a33c1b7be `packages/blue-app/src/main/live-mixer-playback.integration.test.ts` lines 2644–2683 wait for a receipt between each operation. Remove exercises Undo and Redo before correction. Cut exercises deletion without replay. This evidence does not promise immediate recovery before an acknowledgement.

## Goals and limits

Test the exact same-strip superseding removal on an ordinary managed Score pass. Preserve independent history of all edits. Keep existing discontinuity, refusal and stale-branch guards. Earlier independent transfers and recovery from rejected native submissions are separate work.

## Decisions

Use a private model witness for the exact inverse and forward operation, before and after history identities, stable entry and actual previous publication. Only the exact adjacent inverse can change the isolated view. A cloned document with equal text has no authority. During playback the previously adopted owners, layout, pass, delivery revision and settlement barrier must agree before preparing another view. A missing receipt, interruption, stale completion, session stop, competing edit or changed identity invalidates the chain. Leave the committed project and ordinary Undo intact even when audio must wait. Do not report a pending authored revision as sounding. Keep Master last.

## Verification and risks

Start with Pre A B C, Post D E. Append unavailable X and move C and B before X. Removing C projects Pre A B. Undo restores A B C and Redo returns to A B. Correct X after Redo and verify it before B moves. Compare independent per-frame stereo references, actual history and ordinary reload. Distinguish controlled capture from physical hardware. Roll back to safe deferral by removing the additional adjacency proof and queue use together.

## Electron UI reference

Use `packages/blue-app/src/main/live-mixer-playback.integration.test.ts` and `packages/blue-app/src/renderer/components/workbench/panels/MixerPanel.tsx` at a33c1b7be. The existing menu and Cmd/Ctrl+Z and Shift+Cmd/Ctrl+Z controls retain their layout. Compare the unchanged pending status row against the 305h warning captures at 1440 × 900 and 900 × 650. Verify actual new messages through guarded tests. No new controls or styles.

## Constitution and license review

Original GPL-3.0-or-later Rust. No new assets, dependencies, execution permissions, OS services, Node responsibilities, packaging or license obligations.

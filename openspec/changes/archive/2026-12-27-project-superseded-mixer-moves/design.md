## Context

Electron's `packages/blue-app/src/main/live-mixer-playback.integration.test.ts` lines 2472–2479 and 2645–2692 distinguish cutting or removing the first waiting mover from publishing its move. Start with Pre A B C and Post D E. Append an unavailable X to Post, move C then B just before X and remove C. The first valid projected sound is Pre A B and Post D E. The authored placement is Pre A and Post D E B X.

## Goals and limits

Only consecutive same-strip operations against a locally excluded single paste onto a populated Post chain qualify. Both move commands identify the same predecessor state. The surviving processor’s index is recorded after the first leaves Pre, so either original Pre order is valid. The pass must independently validate the actual processors. Preserve separate middle-paste proofs. A previously submitted refusal, ambiguous acknowledgement, branch change, intervening edit, unconfirmed ownership or retired session cannot authorize the sequence. Later work owns reestablishing partial audio automatically on history replay and broader interleavings.

## Decisions

Use stable keys, exact predecessor publications and a recorded Pre origin. On a detached copy, undo only B’s position and remove X. Drop the authority on any mismatch. Do not create revisions, allocate new entry keys or grant history rights to projections.
Removal of X needs only the current image. Correcting X must first place X after E while B remains in Pre, then move B to Post immediately before X. Do not publish C again or invent a group. Keep the Mixer and Master last. Roll back by deferring this sequence to next Play.

## Verification and risks

Check shape and identity across both resolutions, unchanged authored XML and revision, detached view isolation and rejection of stale, replayed and mismatched edits.

## UI scope

No visible change. The portable model only computes detached images.

## Constitution and license review

Original Rust implementation in the existing GPL-3.0-or-later scope. Electron is a behavior reference. No new dependencies, services, Node helper responsibilities, packaging, assets, permissions or attribution changes.

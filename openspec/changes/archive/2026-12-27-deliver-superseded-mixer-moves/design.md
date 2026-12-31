## Context

Electron's `packages/blue-app/src/main/live-mixer-playback.integration.test.ts` lines 2472–2479 and 2645–2692 distinguish cutting or removing the first waiting mover from publishing its move. Start with Pre A B C and Post D E. Append an unavailable X to Post, move C then B just before X and remove C. The first valid projected sound is Pre A B and Post D E. The authored placement is Pre A and Post D E B X.

## Goals and limits

Only consecutive same-strip operations against a locally excluded single paste onto a populated Post chain qualify. Both move commands identify the same predecessor state. The surviving processor’s index is recorded after the first leaves Pre, so either original Pre order is valid. The pass must independently validate the actual processors. Preserve separate middle-paste proofs. A previously submitted refusal, ambiguous acknowledgement, branch change, intervening edit, unconfirmed ownership or retired session cannot authorize the sequence. Later work owns reestablishing partial audio automatically on history replay and broader interleavings.

## Decisions

Use the same settlement and interruption checks as an independent paste. Before releasing the remaining move verify current layout, confirmed owner, pass, publication and unused delivery slots. Preserve protective mute and Send closures. Report removal separately from full application. Retire on uncertain adoption.
Removal of X needs only the current image. Correcting X must first place X after E while B remains in Pre, then move B to Post immediately before X. Do not publish C again or invent a group. Keep the Mixer and Master last. Roll back by deferring this sequence to next Play.

## Verification and risks

Check the queue against missing, interrupted and confirmed receipts. Compare paced file-only captures with independent signal calculations and check actual selection, history and reload separately. Never open a physical device.

## Electron UI reference

Use existing Cut, Remove and Output. Compare the existing Mixer in `packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx` at 791cae4fb and the integration cases above. No new controls, layout or typography. Use the matched Electron and GPUI status captures from Phase 305f6 at 1440 × 900 and 900 × 650 as the baseline for the unchanged Output presentation. Report any unverified native interaction separately.

## Constitution and license review

Original Rust implementation in the existing GPL-3.0-or-later scope. Electron is a behavior reference. No new dependencies, services, Node helper responsibilities, packaging, assets, permissions or attribution changes.

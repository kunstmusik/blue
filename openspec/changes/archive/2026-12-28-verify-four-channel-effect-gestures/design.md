## Context

Electron packages/blue-app/src/main/live-mixer-project.ts requires matching input and output counts. Phase 310e qualifies a limited independent per-lane processor. The control surface and history remain Rust-owned.

## Decisions

Use existing effect commands and the normal Mixer publication path. Verify that mismatches preserve the previous audio, and corrected matching programs sound in the same pass. Keep initial dry admission, existing routing and Master last.

## Risks and verification

Use rendered input and a controlled silent engine. Measure all lanes independently in the same run, separating settled PCM from exact host transition evidence. Check history actions, stable ownership, late refusal and Undo or correction. Saved rack startup, active automation, other sites and other playback profiles remain separate.

## Electron UI reference

The matched Phase 305h Mixer captures use packages/blue-app/src/renderer/components/workbench/panels/MixerPanel.tsx at 21a91d830. Recheck the existing amber Callout placement between settings and strips at 1440 × 900 (100%) and 900 × 650 (120%) on macOS 2×. The change restores delivery to this slot and keeps the next command visible.

Reuse the existing controls and warning above the strips. The first desktop run displaced Mixer with Output after a rejected insert. Keep fixed rack projection corrections in Mixer, including their revision and required width, without changing engine failure handling. Preserve later notices and retire the status after confirmation. This restores the existing pending-chain interaction. No new visual treatment.

## Constitution and license review

Original code, existing terms and synthetic test input. No added dependency, platform service or asset.

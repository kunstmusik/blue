## Context

Electron packages/blue-app/src/main/live-mixer-project.ts requires matching input and output counts. Electron packages/blue-data/src/blue-data/csd-mixer-codegen.ts initializes processors at the compiled width. Phase 310g verifies enabled saved four-channel Master Post owners. The control surface and history remain Rust-owned.

## Decisions

Use existing effect commands and the normal Mixer publication path. Use a saved project with distinct gains and identify both processors independently. Confirm playback retains existing routing and Master last through bypass, insertion and Undo.

## Risks and verification

Use rendered input and a controlled silent engine. Measure all lanes independently in the same run, separating settled PCM from exact host transition evidence. Check history actions, stable ownership, late refusal and Undo or correction. Initially bypassed racks, active automation, other sites and other playback profiles remain separate.

## UI scope

No visible change. Reuse the existing Mixer controls and notice mechanism.

## Constitution and license review

Original code, existing terms and synthetic test input. No added dependency, platform service or asset.

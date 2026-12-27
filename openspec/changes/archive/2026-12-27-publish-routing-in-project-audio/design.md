## Context

Electron shared-project-playback.ts and shared-playback-parity.integration.test.ts provide the reference for retaining the same sounding graph during live edits. Rust owns the audio lifecycle. A shared launcher can own several simultaneous transports. A routing edit must keep each one on the same session and subsequent transactions must use the acknowledged Mixer revision.

## Decisions

Compose the existing prepared launcher and the compiler-owned companion. Require both capability sets and maintain one owner from startup through retirement. Keep the ordinary launcher available when the combination is ineligible before publication. Compare measured held samples and check shared revision guards.

The native contract separates two checks. `OrchestraFences::mixer` protects input bindings and stays constant with dynamic routing. Both preparation and adoption in `RuntimeScoreSharedSession.cpp` compare the transaction header to `OrchestraFences::appliedMixer`, populated by `MixerRevisionPublication::completedRevision()`. Use the last confirmed revision here. Check before the first edit and after more than one edit. Fixed launchers keep their existing baseline.

## UI scope

No visible change. Keep the existing Mixer gestures and audio controls.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later scopes. Blue's Electron and native engine sources are behavioral references. No new runtime, build or packaging dependencies, assets, platform integration, native bindings, helper responsibilities, Node dependency or grant. Check engine behavior only with controlled silent fixtures. Retain existing supported platform paths and failure handling.

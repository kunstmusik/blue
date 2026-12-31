## Context

Electron csd-mixer-codegen.ts places Balance after Post. live-routing-reconciliation.ts refuses newly created Stereo and Dual Pan controls. Native LiveMixerHost already exposes route pan as a control separate from level.

## Decisions

Treat the normalized parameter range as 0 through 1 with center 0.5. Preserve separate control identities through commit, preview, restore, gate changes and slot reuse. Keep compiled panners on their ordinary channels. Never approximate an unavailable panning mode. Use controlled stereo audio to distinguish main and Send levels.

## UI scope

No visible change. Existing pan controls, geometry and feedback remain in place. This changes audio delivery.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later scopes. Blue's Electron and native engine sources are behavioral references. No new runtime, build or packaging dependencies, assets, platform integration, native bindings, helper responsibilities, Node dependency or grant. Check engine behavior only with controlled silent fixtures. Retain existing supported platform paths and failure handling.

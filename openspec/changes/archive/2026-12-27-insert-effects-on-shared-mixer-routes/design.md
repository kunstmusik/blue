## Context

Electron shared-project-playback.ts and shared-playback-parity.integration.test.ts provide the reference for retaining the same sounding graph during live edits. Rust owns the audio lifecycle. A shared pass with working Sends also needs a safe way to insert, move and bypass processors without interrupting a held Clip.

## Decisions

Carry the existing stereo insert profile and its capability check into the eligible shared route, preserving plain routing fallback where safe. Keep the Mixer after every source and do not change ordinary disk generation. Use the same control and queue paths. Compare a timed stereo recording against calculated independent gains.

## UI scope

No visible change. Keep the existing Mixer gestures and audio controls.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later scopes. Blue's Electron and native engine sources are behavioral references. No new runtime, build or packaging dependencies, assets, platform integration, native bindings, helper responsibilities, Node dependency or grant. Check engine behavior only with controlled silent fixtures. Retain existing supported platform paths and failure handling.

## Context

Electron shared-project-playback.ts and shared-playback-parity.integration.test.ts provide the reference for retaining the same sounding graph during live edits. Rust owns the audio lifecycle. A successful route change on Clips alone does not prove continuity for the other sources sharing Project Audio.

## Decisions

Use existing managed-input, Blue Live and audition entry points with deterministic generated events only. Inspect the actual playback owner. Separate simulated device checks from physical connections and audible acceptance. Do not broaden project execution permissions.

## UI scope

No visible change. Keep the existing Mixer gestures and audio controls.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later scopes. Blue's Electron and native engine sources are behavioral references. No new runtime, build or packaging dependencies, assets, platform integration, native bindings, helper responsibilities, Node dependency or grant. Check engine behavior only with controlled silent fixtures. Retain existing supported platform paths and failure handling.

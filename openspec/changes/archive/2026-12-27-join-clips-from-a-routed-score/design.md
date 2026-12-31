## Context

Electron shared-project-playback.ts and shared-playback-parity.integration.test.ts provide the reference for retaining the same sounding graph during live edits. Rust owns the audio lifecycle. The Score-first launcher currently sends every Mixer project to the ordinary writer. An eligible project should be able to retain its graph and launch a Clip on the same pass.

## Decisions

Qualify a narrow host-free Score with an eligible non-media launcher. Decide startup off the UI thread wherever compilation is involved. Keep ordinary playback available when selection is unsupported. Check the final Mixer remains last. Prefer preserving the original startup and existing script guards over widening the eligibility test.

## UI scope

No visible change. Keep the existing Mixer gestures and audio controls.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later scopes. Blue's Electron and native engine sources are behavioral references. No new runtime, build or packaging dependencies, assets, platform integration, native bindings, helper responsibilities, Node dependency or grant. Check engine behavior only with controlled silent fixtures. Retain existing supported platform paths and failure handling.

## Context

Electron shared-project-playback.ts and shared-playback-parity.integration.test.ts provide the reference for retaining the same sounding graph during live edits. Rust owns the audio lifecycle. Blue already supports live route changes during standalone Score playback. The same gestures need to reach the confirmed Mixer when Clips or powered Project Audio owns the session.

## Decisions

Qualify Clips-first and powered launcher sessions before extending startup choice to further modes. Let the worker own preparation and retain the existing handoff and queue invalidation. Exercise controlled channels, audition or MIDI and shared Score transport only where supported. Track device, scheduling and platform qualifications separately.

## UI scope

No visible change. Keep the existing Mixer gestures and audio controls.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later scopes. Blue's Electron and native engine sources are behavioral references. No new runtime, build or packaging dependencies, assets, platform integration, native bindings, helper responsibilities, Node dependency or grant. Check engine behavior only with controlled silent fixtures. Retain existing supported platform paths and failure handling.

## Context

Electron shared-project-playback.ts and shared-playback-parity.integration.test.ts provide the reference for retaining the same sounding graph during live edits. Rust owns the audio lifecycle. The shared scheduler and the live Mixer each require an exact match to the compiled program. Routing must be bound to the final shared startup after the input and launcher code has been added.

## Decisions

Start with an empty stereo rack, one eligible numeric assignment and its dry path to Master. Qualify Sends and new Subchannels first. Keep unsupported sources, automation, panning and extra inserts on existing paths. Preserve the compiled meter layout when metering is enabled. Retain proof of the actual compiler output rather than signing supplied text. Evaluate eligibility off the UI thread and preserve Mixer execution after the source and any relevant helper.

## UI scope

No visible change. Keep the existing Mixer gestures and audio controls.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later scopes. Blue's Electron and native engine sources are behavioral references. No new runtime, build or packaging dependencies, assets, platform integration, native bindings, helper responsibilities, Node dependency or grant. Check engine behavior only with controlled silent fixtures. Retain existing supported platform paths and failure handling.

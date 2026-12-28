## Context

Compare Electron metering and the existing Rust Mixer settings and meter readers.

## Decisions

Use the acknowledged route and run identity. Measure controlled samples against peak and RMS readings within the actual meter window. Keep telemetry out of project history and document next-Play settings.

## Risks and verification

Classify Mixer enablement, panning enablement, meter profiles and render tail independently. Check peak and RMS, clear, disable, restart and teardown with known PCM and preserved history. Distinguish simulated checks, real silent engine captures and any unavailable hardware or platform evidence.

## UI scope

No visible change. Qualify playback and command behavior through existing controls and test seams.

## Constitution and license review

Original Rust and tests under existing terms. No new dependencies, assets, native services or grants.

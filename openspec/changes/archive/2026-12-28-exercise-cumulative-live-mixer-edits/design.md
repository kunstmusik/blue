## Context

Compare Electron sustained Mixer workloads. Keep the 48-insert benchmark, device deadlines and performance engineering separate.

## Decisions

Count actual accepted operations and reversals. Use an independent signal prediction anchored to adoption frames. Distinguish Score, Clips and joined playback, power modes and physical versus simulated evidence. Reuse qualified failure fixtures where their limits are explicit.

## Risks and verification

Exercise 100 changes and reversals at 44.1 and 48 kHz, recording supported Score, Clip, shared and power combinations. Check independently predicted PCM and final saved render. Record coverage for failure, exhaustion, recovery, cancellation and shutdown. Distinguish simulated checks, real silent engine captures and any unavailable hardware or platform evidence.

## UI scope

No visible change. Qualify playback and command behavior through existing controls and test seams.

## Constitution and license review

Original Rust and tests under existing terms. No new dependencies, assets, native services or grants.

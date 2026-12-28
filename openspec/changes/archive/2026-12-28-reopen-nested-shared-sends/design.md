## Context

Electron packages/blue-data/src/blue-data/csd-mixer-codegen.ts and packages/blue-data/src/mixer/live-mixer-plan.ts preserve ordered Pre and Post processing. Use Rust’s existing shared execution and routing contracts.

## Decisions

Keep authored strip identities independent of processing order. Reuse the existing graph, gate and meter binding logic and leave Master last. A pending output retarget must invalidate the earlier prepared graph. Preserve stereo manual control and existing effect, automation and capacity checks.

## Risks and verification

Test nested Pre and Post Sends, parallel paths, dormant edges, ambiguous names, stale preparation and restoration. Check stereo PCM from a held Clip independently of the graph under test. Keep limits on automated layouts and processor chains. Record which start orders and capacities were exercised.

## UI scope

No visible change. Reuse the existing Mixer controls and notice mechanism.

## Constitution and license review

Original code, existing terms and synthetic test input. No added dependency, platform service or asset.

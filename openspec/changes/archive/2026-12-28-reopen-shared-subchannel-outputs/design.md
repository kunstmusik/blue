## Context

Electron packages/blue-data/src/blue-data/csd-mixer-codegen.ts and packages/blue-data/src/mixer/live-mixer-plan.ts preserve ordered Pre and Post processing. Use Rust’s existing shared execution and routing contracts.

## Decisions

Keep authored strip identities independent of processing order. Reuse the existing graph, gate and meter binding logic and leave Master last. A pending output retarget must invalidate the earlier prepared graph. Preserve stereo manual control and existing effect, automation and capacity checks.

## Risks and verification

Exercise reverse-authored main outputs, empty strips, converging paths, stale preparation and restoration. Reject ambiguous destinations and cycles even when muted. Compare actual held audio to an independent signal calculation. Distinguish launcher-first checks from Score-first eligibility.

## UI scope

No visible change. Reuse the existing Mixer controls and notice mechanism.

## Constitution and license review

Original code, existing terms and synthetic test input. No added dependency, platform service or asset.

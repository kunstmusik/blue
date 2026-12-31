## Context

Every audible Send and strip output must use the intended gate. A missing gate can currently panic and a surplus could hide a change in ordering. Follow the Phase 217 audit and the current Rust ownership requirements.

## Goals / Non-Goals

Portable routing validation. Keep the existing gate algorithm and native protocol. No change in the sound of a valid graph.

## Decisions

Consume a gate for each enabled Pre and Post Send in authored order, then the output of each strip through Master. Verify exhaustion explicitly. Use the same diagnostic and fallback path for both mismatch directions.

## Risks / Trade-offs

Disabled Sends do not consume an entry. Unequal Solo paths distinguish positions which would be indistinguishable if all gates were open. Preserve ordering when switching between fixed and dynamic routing.

## UI scope

No visible change. The work strengthens an existing model invariant.

## Constitution and license review

Original Rust work in the existing GPL-3.0-or-later scope. Electron supplies a behavior reference. Preserve typed history and the engine boundary. No change to XML, dependencies, notices, bundled assets, platform APIs or Node use. No new permissions or device access.

## Context

Electron's packages/blue-data/src/blue-data and live-orchestra-plan implementation separate public target numbers from private voices. Compare native/blue-engine/src/csound/StockOrchestraRevision.cpp and the shared target checks in RuntimeScoreHost.cpp. The Rust launcher and scheduled Score have different startup authority.

## Decisions

Keep the original shared program and controls as the source of truth. Use a sealed companion derived from the actual launcher plans and routing image. Reuse existing body validation and typed compiler ranges, reserving private voices before the Mixer. Relocate both Mixer declaration and always-on event, preserving Master last and the shared voice prefix. Do not infer authority from matching strings alone. Retain public p1 and the original document, assignment, instrument number, strip, dependency and generation checks. A rejected candidate must leave the admitted image unchanged. A saved project and a normal export retain their existing format.

## Risks and verification

Exercise canonical reload, changed body, wrong owner or graph, stale dependencies and changed layout. Reject unsupported inputs before executing any host callbacks or composing a partial replacement. Verify the generated voice and Mixer order and that the ordinary scheduled and shared paths still work. Actual engine adoption, error recovery, held-note PCM and explicit desktop Apply remain subsequent work.

## UI scope

No visible change. This phase supplies the portable preparation boundary only.

## Constitution and license review

Original Rust and test inputs under existing terms. No additional runtime, asset, native service, dependency or host grant.

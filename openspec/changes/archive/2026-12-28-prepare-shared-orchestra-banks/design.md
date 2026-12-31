## Context

Compare Electron packages/blue-data/src/blue-data/live-orchestra-plan.ts and native StockOrchestraRevision.cpp. Mixer strip order, public number and private voice index are independent.

## Decisions

Allocate disjoint bounded private ranges in a deterministic order. Map the actual writer through the routing layout and keep the Mixer after every private voice. Preserve original public Score and Clip targets, validate the available fields and fractional precision per bank. Never install another instrument's pending text as part of the selected change. Refuse unknown or ambiguous identity and incompatible dependencies before publication.

## Risks and verification

Test sparse and reversed ownership, public targets, private ranges and Mixer order. Check independent replacements and incompatible candidates, including refresh and history. Distinguish simulated checks, real silent engine captures and any unavailable hardware or platform evidence.

## UI scope

No visible change. This change concerns compiler or host behavior and its tests.

## Constitution and license review

Original Rust and tests under existing terms. No new dependencies, assets, native services or grants.

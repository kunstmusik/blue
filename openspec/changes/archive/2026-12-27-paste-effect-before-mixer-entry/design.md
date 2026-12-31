## Context

Phase 305g extends the existing portable Mixer patch, WASM adapter tests and JS types. Existing after and append payloads remain valid.

## Decisions

Use a separate `pasteEffectBefore` variant with a required entry ID. Share the existing destination check, transfer validation, identity allocation and inverse with `pasteEffect`. Preserve the live class of the corresponding placement, including Master Post. Resolve the destination entry before mutation and capture its channel, tap and index as the insertion location. After the preceding row and before the next row identify the same interior location. A first-row insertion cannot start a middle-insertion proof. During an existing proof it can qualify as an independent paste on a disjoint chain under the same checks as an interior paste or append. This avoids an ambiguous pair of optional anchors and a second move revision. See `packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx` at 34c2ed541 for the index before each entry.

## Risks / Trade-offs

Every exhaustive consumer needs a new case. Exercise ordered XML, generation, stale anchors, live classification and replay on the existing portable paths. No new engine admission claim.

## UI scope

No visible change. The companion desktop change owns marker rendering, focus and gestures.

## Constitution and license review

Original GPL-3.0-or-later Rust work and tests within existing license scopes. Electron supplies behavior only. Preserve canonical XML, typed history and the existing live reconciliation contract. No new runtime, build or packaging dependencies, Node helpers, assets, native services or license notices.

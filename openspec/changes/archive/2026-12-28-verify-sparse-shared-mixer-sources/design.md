## Context

Phase 291 verifies two sources, and Phase 292 covers Track ownership. Electron packages/blue-app/src/main/live-routing-workflow.integration.test.ts is the reference for independent source routing.

## Decisions

Resolve assignments by identity, preserving unambiguous legacy names when no association exists. Keep the same shared graph and its capacity limits. Run the Mixer after its sources and process Master last. Keep multiple linked Track owners as a separate check. The source identity query excludes pending Subchannels so an over-budget edit cannot invalidate a still-running voice. Apply the full site limit at startup, and require the same direct writers for both the launcher catalog and the routing companion.

## Risks and verification

Reverse strip order and exercise three nonconsecutive assignments after canonical reload. Compare model ownership with measured silent stereo captures on one pass. Check conflicts, missing writers and capacity before adoption. Distinguish refusal of a routing companion from refusal to open a project.

## UI scope

No visible change. Reuse the existing Mixer controls and notice mechanism.

## Constitution and license review

Original code, existing terms and synthetic test input. No added dependency, platform service or asset.

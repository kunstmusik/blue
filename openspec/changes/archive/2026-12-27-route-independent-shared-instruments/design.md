## Context

Electron’s `live-routing-workflow.integration.test.ts` edits independently routed sources in Score, Clips and joined playback. The Rust shared companion assumes a single assignment and source even when the project has two ordinary stereo voices and explicit links. Electron comparison at e32039b50 uses `packages/blue-app/src/main/live-routing-reconciliation.ts`, `score-automation-runtime-sync.ts` and `live-routing-controls.integration.test.ts`. The managed Rust engine owns the current route and checks confirmed control identities. The Mixer must run after Blue's audio producers.

## Goals / Non-Goals

Allow two compatible direct stereo numeric Orchestra writers with one-to-one source ownership, even when the mixer strip order differs from the arrangement. Retain the one-source behavior. Keep Track-owned ingress and unproved writers separate. Preserve the compiled ordering and identities of all strips and each saved manual Send in the admitted layout. Keep current per-tap, Subchannel, panning, startup automation and insert restrictions. Measure each of two held voices through separate control and routing gestures, including cancellation and history. Check startup identity, delayed changes and incompatible input. Do not grant new access to external code or replace the running project to simulate a live change.

## Decisions

Resolve every eligible numeric assignment to one distinct source by association or legacy name according to the stock compiler, preserving strip slot order. Check sources and their taps independently. Restrict live metadata to qualified launcher layouts, keep unqualified projects on their current fallback and ordinary output unchanged. Compare the held pitches separately and verify that the final Mixer follows both voices. Check both launcher directions at their respective owners and record exact playback exercised.

## Risks / Trade-offs

Matching by position can retarget gain, mute, a Send or a meter. Never infer authority from a display name for another explicitly associated channel. Preserve the original attachment on rejected startup changes. Reject an unproven owner or unsupported gesture with the current playback preserved. Roll back this isolated delivery path if qualification fails.

## UI scope

No visible change. Reuse existing controls, layout, type roles, keyboard dispatch and editing commands. The changes affect what sounds during playback.

## Constitution and license review

Original Rust work and tests within the existing GPL-3.0-or-later scope. Electron is a behavior reference. No new runtime, build or packaging dependencies, Node integration, platform services, third-party code, assets or notices. Keep portable state deterministic. Verify silent engine output separately from hardware.

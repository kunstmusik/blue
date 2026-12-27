## Context

The host must distinguish a curve actually running in the engine from a rejected assignment and a handback awaiting its final fixed value. Electron comparison at e32039b50 uses `packages/blue-app/src/main/live-routing-reconciliation.ts`, `score-automation-runtime-sync.ts` and `live-routing-controls.integration.test.ts`. The managed Rust engine owns the current route and checks confirmed control identities. The Mixer must run after Blue's audio producers.

## Goals / Non-Goals

Check the installed curve and the attachment before publishing any route that depends on it. Preserve safe mute closures and the prior confirmed graph on a rejected or uncertain edit. Do not grant new access to external code or replace the running project to simulate a live change.

## Decisions

Verify both directions of the ownership mapping under the engine peer's serialized command path, before a wire-identical shortcut or publication. Refuse missing definitions, stale or absent locks and changed sites. Only an acknowledged change refreshes handles. Reuse the native binding generation and the existing receiver.

## Risks / Trade-offs

A retained lock alone can describe an incomplete release. Keep shared sessions and unqualified changes fenced. Reject an unproven owner or unsupported gesture with the current playback preserved. Roll back this isolated delivery path if qualification fails.

## UI scope

No visible change. Reuse existing controls, layout, type roles, keyboard dispatch and editing commands. The changes affect what sounds during playback.

## Constitution and license review

Original Rust work and tests within the existing GPL-3.0-or-later scope. Electron is a behavior reference. No new runtime, build or packaging dependencies, Node integration, platform services, third-party code, assets or notices. Keep portable state deterministic. Verify silent engine output separately from hardware.

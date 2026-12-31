## Context

A composer should be able to adjust an automated Send while a Clip sustains and Score transport joins or stops. Electron comparison at e32039b50 uses `packages/blue-app/src/main/live-routing-reconciliation.ts`, `score-automation-runtime-sync.ts` and `live-routing-controls.integration.test.ts`. For shared playback compare `packages/blue-app/src/main/engine-bridge.ts` and the project-beat clock in `native/blue-engine/src/engine/RuntimeScoreSession.cpp`. The managed Rust engine owns the current route and checks confirmed control identities. The Mixer must run after Blue's audio producers.

## Goals / Non-Goals

Use the confirmed Project Audio routing receipt to deliver eligible shared curves. Preserve unrelated voices, Score transport ownership, history and manual release. Do not grant new access to external code or replace the running project to simulate a live change.

## Decisions

Use the existing shared queue and worker with confirmed controls and authored timing. Reject unconfirmed, stale or unsupported assignments. Keep clip preparation and route history from substituting an unrelated writer. Record unsupported simultaneous edits separately.

## Risks / Trade-offs

Clip refresh and startup may support different projects from the running session. Do not restart the shared run to simulate a continuous edit. Reject an unproven owner or unsupported gesture with the current playback preserved. Roll back this isolated delivery path if qualification fails.

## UI scope

No visible change. Reuse existing controls, layout, type roles, keyboard dispatch and editing commands. The changes affect what sounds during playback.

## Constitution and license review

Original Rust work and tests within the existing GPL-3.0-or-later scope. Electron is a behavior reference. No new runtime, build or packaging dependencies, Node integration, platform services, third-party code, assets or notices. Keep portable state deterministic. Verify silent engine output separately from hardware.

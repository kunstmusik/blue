## Context

Project Audio can play Clips and Score in one session. A new Send must use the Score transport beat even when Clips continue independently. Electron comparison at e32039b50 uses `packages/blue-app/src/main/live-routing-reconciliation.ts`, `score-automation-runtime-sync.ts` and `live-routing-controls.integration.test.ts`. For shared playback compare `packages/blue-app/src/main/engine-bridge.ts` and the project-beat clock in `native/blue-engine/src/engine/RuntimeScoreSession.cpp`. The managed Rust engine owns the current route and checks confirmed control identities. The Mixer must run after Blue's audio producers.

## Goals / Non-Goals

Verify that the existing native route ports and handoff follow project beats with shared playback. Admit compatible shared controls only on a peer with all required automation capabilities and a confirmed attachment. Do not grant new access to external code or replace the running project to simulate a live change.

## Decisions

Use the shared transport clock in the native engine. Check paused and parked positions separately from an advancing transport, including join or restart. The host owns route target identity and admission. Check the behavior of old peers without reducing manual routing support.

## Risks / Trade-offs

An ordinary seconds-based curve can sound correct at 60 BPM by coincidence. Use a different tempo, asymmetric points and a silent captured reference. Reject an unproven owner or unsupported gesture with the current playback preserved. Roll back this isolated delivery path if qualification fails.

## UI scope

No visible change. Reuse existing controls, layout, type roles, keyboard dispatch and editing commands. The changes affect what sounds during playback.

## Constitution and license review

Original Rust work and tests within the existing GPL-3.0-or-later scope. Electron is a behavior reference. No new runtime, build or packaging dependencies, Node integration, platform services, third-party code, assets or notices. Keep portable state deterministic. Verify silent engine output separately from hardware.

## Context

Shared Project Audio needs the authored time coordinates for live route curves. Reusing the ordinary pass transformation would apply tempo or start offset twice. Electron comparison at e32039b50 uses `packages/blue-app/src/main/live-routing-reconciliation.ts`, `score-automation-runtime-sync.ts` and `live-routing-controls.integration.test.ts`. For shared playback compare `packages/blue-app/src/main/engine-bridge.ts` and the project-beat clock in `native/blue-engine/src/engine/RuntimeScoreSession.cpp`. The managed Rust engine owns the current route and checks confirmed control identities. The Mixer must run after Blue's audio producers.

## Goals / Non-Goals

Qualify the shared Score and Clips route projection independently of ordinary playback. Keep live input without a shared Writer and automated startup outside admission. Do not grant new access to external code or replace the running project to simulate a live change.

## Decisions

Validate the running plan and lane domain. Use the original ordered points and curve type, and represent a constant hold unambiguously. Only permit controls present after confirmed shared routing expansion. Keep inactive panning and unsupported changes ineligible.

## Risks / Trade-offs

Project beats must survive a nonzero render start and tempo change. Preserve the original compiled controls and their ownership. Reject an unproven owner or unsupported gesture with the current playback preserved. Roll back this isolated delivery path if qualification fails.

## UI scope

No visible change. Reuse existing controls, layout, type roles, keyboard dispatch and editing commands. The changes affect what sounds during playback.

## Constitution and license review

Original Rust work and tests within the existing GPL-3.0-or-later scope. Electron is a behavior reference. No new runtime, build or packaging dependencies, Node integration, platform services, third-party code, assets or notices. Keep portable state deterministic. Verify silent engine output separately from hardware.

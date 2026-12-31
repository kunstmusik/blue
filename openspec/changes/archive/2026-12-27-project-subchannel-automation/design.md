## Context

The host can automate new Mixer ports, but the Score projection only recognizes a single Send. A composer should be able to draw a level or Balance curve while listening. Electron comparison at e32039b50 uses `packages/blue-app/src/main/live-routing-reconciliation.ts`, `score-automation-runtime-sync.ts` and `live-routing-controls.integration.test.ts`. The managed Rust engine owns the current route and checks confirmed control identities. The Mixer must run after Blue's audio producers.

## Goals / Non-Goals

Qualify new Subchannel levels and Balance alongside independently authored Sends. Retain each domain, clock, manual fallback and stable identity across edit and history. Do not grant new access to external code or replace the running project to simulate a live change.

## Decisions

Reuse the installed controls projection and its clock. Identify each route by owner, kind and parameter, and require a current opaque endpoint at delivery. Reject compiled, shared and inactive controls. Separate automation qualification from admitting a new graph. Keep unrelated previews available and report deferral when the change would need a new routing image.

## Risks / Trade-offs

A level and Balance share a physical slot. Each must keep its own identity and legal range. Reject an unproven owner or unsupported gesture with the current playback preserved. Roll back this isolated delivery path if qualification fails.

## UI scope

No visible change. Reuse existing controls, layout, type roles, keyboard dispatch and editing commands. The changes affect what sounds during playback.

## Constitution and license review

Original Rust work and tests within the existing GPL-3.0-or-later scope. Electron is a behavior reference. No new runtime, build or packaging dependencies, Node integration, platform services, third-party code, assets or notices. Keep portable state deterministic. Verify silent engine output separately from hardware.

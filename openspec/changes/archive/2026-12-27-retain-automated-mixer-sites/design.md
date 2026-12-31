## Context

A composer should be able to add a parallel route without removing the automation that already drives a Send or Subchannel. Electron comparison at e32039b50 uses `packages/blue-app/src/main/live-routing-reconciliation.ts`, `score-automation-runtime-sync.ts` and `live-routing-controls.integration.test.ts`. The managed Rust engine owns the current route and checks confirmed control identities. The Mixer must run after Blue's audio producers.

## Goals / Non-Goals

Qualify a separate ordinary Score routing proposal with explicit required automation identities. Resolve owner, physical slot and incarnation against the confirmed graph and distinguish a changed attachment from an unrelated graph edit. Do not grant new access to external code or replace the running project to simulate a live change.

## Decisions

Keep the original strict projection and the compiled controls. Derive requirements from eligible enabled dynamic bindings in the portable model. The proposal cannot attest that the engine received those curves. Give the host enough information to verify that independently, including the source, tap, position and destination of Sends and the output of Subchannels.

## Risks / Trade-offs

Recycling a slot must not transfer its writer. Defer a moved automated path, mode change, unsupported processor, shared clock, or joint curve and route mutation. Reject an unproven owner or unsupported gesture with the current playback preserved. Roll back this isolated delivery path if qualification fails.

## UI scope

No visible change. Reuse existing controls, layout, type roles, keyboard dispatch and editing commands. The changes affect what sounds during playback.

## Constitution and license review

Original Rust work and tests within the existing GPL-3.0-or-later scope. Electron is a behavior reference. No new runtime, build or packaging dependencies, Node integration, platform services, third-party code, assets or notices. Keep portable state deterministic. Verify silent engine output separately from hardware.

## Context

The desktop currently verifies Send automation receipts alone. A new Subchannel should remain controllable during an ordinary stereo Score. Electron comparison at e32039b50 uses `packages/blue-app/src/main/live-routing-reconciliation.ts`, `score-automation-runtime-sync.ts` and `live-routing-controls.integration.test.ts`. The managed Rust engine owns the current route and checks confirmed control identities. The Mixer must run after Blue's audio producers.

## Goals / Non-Goals

Follow the confirmed level and Balance independently alongside Sends. Return each lane to its stored amount only after successful release. Do not grant new access to external code or replace the running project to simulate a live change.

## Decisions

Recheck ownership at queue admission and worker delivery. Keep the independent lease and stable site through valid gates. Preserve assignment and release ordering, Undo before and after failure, and terminal cancellation. Permit one changed route curve per command. Defer a multi-lane gesture atomically until a batch path is qualified. Use held stereo references for actual sound.

## Risks / Trade-offs

A pending preview and an engine reply may arrive after a newer revision or a different pass. Reject an unproven owner or unsupported gesture with the current playback preserved. Roll back this isolated delivery path if qualification fails.

## UI scope

No visible change. Reuse existing controls, layout, type roles, keyboard dispatch and editing commands. The changes affect what sounds during playback.

## Constitution and license review

Original Rust work and tests within the existing GPL-3.0-or-later scope. Electron is a behavior reference. No new runtime, build or packaging dependencies, Node integration, platform services, third-party code, assets or notices. Keep portable state deterministic. Verify silent engine output separately from hardware.

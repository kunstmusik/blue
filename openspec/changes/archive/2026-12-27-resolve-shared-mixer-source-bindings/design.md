## Context

A channel titled Lead can still belong to instrument 1. The compiled CSD resolves that association but the shared routing check currently requires the channel title to be 1, losing live editability after reopen. Electron comparison at e32039b50 uses `packages/blue-app/src/main/live-routing-reconciliation.ts`, `score-automation-runtime-sync.ts` and `live-routing-controls.integration.test.ts`. The managed Rust engine owns the current route and checks confirmed control identities. The Mixer must run after Blue's audio producers.

## Goals / Non-Goals

Resolve the explicit instrument association before considering a historical name-only match. Keep missing, conflicting and ambiguous source ownership out of the optional live companion. Prove a renamed source from XML in saved routing and active playback. Preserve the current set of supported manual layouts and underlying CSD semantics. Do not grant new access to external code or replace the running project to simulate a live change.

## Decisions

Compare the associated strip in `packages/blue-data/src/blue-data/live-orchestra-plan.test.ts` and the Rust stock `csd/orchestra/routing.rs` and scheduled bindings. Keep the proof local to shared source qualification. Check canonical reload and both startup companions. Exercise a renamed pair with the existing silent playback fixture and prove that changing only the display title does not redirect a Send or alter the audio.

## Risks / Trade-offs

A name matching an unrelated assignment is unsafe evidence of ownership. Keep explicit conflicting associations out of the live companion even for an otherwise matching display name. Reject an unproven owner or unsupported gesture with the current playback preserved. Roll back this isolated delivery path if qualification fails.

## UI scope

No visible change. Reuse existing controls, layout, type roles, keyboard dispatch and editing commands. The changes affect what sounds during playback.

## Constitution and license review

Original Rust work and tests within the existing GPL-3.0-or-later scope. Electron is a behavior reference. No new runtime, build or packaging dependencies, Node integration, platform services, third-party code, assets or notices. Keep portable state deterministic. Verify silent engine output separately from hardware.

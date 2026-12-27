## Context

A composer can add a second Send on another tap while a Clip plays, but the shared routing companion currently declines the same pair after save and reopen. This makes the two amounts unavailable for continued live editing. Electron comparison at e32039b50 uses `packages/blue-app/src/main/live-routing-reconciliation.ts`, `score-automation-runtime-sync.ts` and `live-routing-controls.integration.test.ts`. The managed Rust engine owns the current route and checks confirmed control identities. The Mixer must run after Blue's audio producers.

## Goals / Non-Goals

Allow one saved manual Pre Send and one Post Send on the same eligible stereo source, feeding the same or two distinct empty Subchannels. Both strips and all Subchannels must still output to Master. Verify the identity, tap, destination and enabled switch of both Sends. Keep basic dry and single-Send support. Leave inserts, panning, automated startup and other source arrangements outside this extension. Retain independently edited amounts through startup, preview and cancellation, history and real file-only shared playback. Do not grant new access to external code or replace the running project to simulate a live change.

## Decisions

Use the same predicate for the existing live-site metadata and routing companion. Accept only source-owned taps and referenced Subchannels. Compare both Send owners and their compiled slots and compare every saved Send during handover, including a change confined to Post. Compare with Electron’s `live-routing-reconciliation.ts` and `live-routing-workflow.integration.test.ts`. The latter adds a second path during playback and does not prove a saved pair will reopen. Measure unequal gains that distinguish wrong taps or destinations and keep the original performer throughout.

## Risks / Trade-offs

A first-match check can lose a Post-only edit or grant an unconfirmed path after an attachment swap. Keep unsupported startup graphs on the existing fallback and preserve the last confirmed sound. Reject an unproven owner or unsupported gesture with the current playback preserved. Roll back this isolated delivery path if qualification fails.

## UI scope

No visible change. Reuse existing controls, layout, type roles, keyboard dispatch and editing commands. The changes affect what sounds during playback.

## Constitution and license review

Original Rust work and tests within the existing GPL-3.0-or-later scope. Electron is a behavior reference. No new runtime, build or packaging dependencies, Node integration, platform services, third-party code, assets or notices. Keep portable state deterministic. Verify silent engine output separately from hardware.

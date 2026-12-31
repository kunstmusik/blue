## Context

Adding an independent path while a curve plays should leave the current sound under that curve's control. Electron comparison at e32039b50 uses `packages/blue-app/src/main/live-routing-reconciliation.ts`, `score-automation-runtime-sync.ts` and `live-routing-controls.integration.test.ts`. The managed Rust engine owns the current route and checks confirmed control identities. The Mixer must run after Blue's audio producers.

## Goals / Non-Goals

Route supported structural changes through confirmed ordinary Score playback while keeping existing curves. Measure a continuous note across changes, history, later curve edits and release. Do not grant new access to external code or replace the running project to simulate a live change.

## Decisions

Use the same proposal at preparation and delivery. Validate active targets against the projected project, confirmed definitions, current epoch and last accepted graph. Do not elevate a pending assignment to a receipt. Keep unrelated manual controls usable after adoption. Gate changes use the existing safety path.

## Risks / Trade-offs

Authoring and audio acknowledgement can diverge. Avoid publishing a refused point or graph implicitly, and keep a correction path with explicit deferral where necessary. Reject an unproven owner or unsupported gesture with the current playback preserved. Roll back this isolated delivery path if qualification fails.

## UI scope

No visible change. Reuse existing controls, layout, type roles, keyboard dispatch and editing commands. The changes affect what sounds during playback.

## Constitution and license review

Original Rust work and tests within the existing GPL-3.0-or-later scope. Electron is a behavior reference. No new runtime, build or packaging dependencies, Node integration, platform services, third-party code, assets or notices. Keep portable state deterministic. Verify silent engine output separately from hardware.

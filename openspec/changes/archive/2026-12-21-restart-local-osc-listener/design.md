## Context

Changing the preferred port requires stopping the only working listener.

## Goals / Non-Goals

Allow explicit restart of the active loopback OSC listener from Settings and keep the old service on replacement failure. Test pending datagrams, modal guards, rebinding and ordered bundle dispatch.

## Electron UI reference

Compare packages/blue-app/src/renderer/components/settings/OscSettings.tsx and packages/blue-app/src/main/osc-control-service.ts at 2c240bae4. Compare offline screenshots at 1200×768 / 100% zoom and 900×650 / 120% zoom. Retain explicit session-only control.

## Decisions

Bind replacement before retiring an active port. Preserve explicit start and session lifetime, project ownership, command set and loopback restriction.

## Risks / Trade-offs

Bind failure — When the new listener cannot bind, the original continues listening and the user sees a diagnostic.

Restart — When a listener is restarted successfully, old queued input cannot affect later playback.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.

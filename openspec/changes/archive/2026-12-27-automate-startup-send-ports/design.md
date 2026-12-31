## Context

Electron exercises automation on a pre-existing Send in `packages/blue-app/src/main/live-routing-controls.integration.test.ts`. Blue’s native routed Mixer uses a target per token and incarnation. A Send in the initial graph has a routing value but lacks an automation lookup target.

## Goals / Non-Goals

Allow the native engine to install and retain the correct curve before the first block and after eligible route adoption. Keep the ordinary Csound path, currently running global automation, Subchannel controls, startup Send shape validation and old engine behavior intact. Desktop admission is separate.

## Decisions

Register the same name and address for each eligible routed Send within each owning plan. Derive them from validated plan entries. Sort and build off the audio thread. Avoid cross-plan pointer retention and avoid moving the final Mixer. Reuse performer handoff behavior, reject stale targets and protect the running plan on failed adoption. Introduce an additive capability called `live-mixer-startup-send-automation-v1`. A host needs the existing routing, clock and automation handoff contracts in addition to this feature.

## Risks / Trade-offs

A stale writer might target a later Send or lose the installed curve on adoption. Compare startup and adopted levels, manual writes during automation, release, rejected edits and retirement. Keep desktop fallback until an initial curve can be committed with the launcher while it is still parked.

## UI scope

No visible change. This change exercises the native publication and capabilities independently of any GUI.

## Constitution and license review

Original MIT implementation in Blue Engine. Its existing SDK, libraries and notices stay in place. No new build, packaging, runtime or platform dependencies and no added Node use. Use the Electron workflow only as behavioral reference. Retain explicit opt-in tests and keep real-time work bounded. No new host permission or process boundary.

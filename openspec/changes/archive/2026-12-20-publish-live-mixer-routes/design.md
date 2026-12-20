## Context

An output routing edit currently stops playback. Follow `packages/blue-app/src/main/live-routing-reconciliation.ts`, specification 132 and `native/blue-engine/README.md`. The reference baseline is `2719d54d9`.

## Goals / Non-Goals

Reassign a channel output between eligible fixed mixer destinations. Preserve a complete acyclic graph and the playing score during publication. Dynamic bus creation, sends and route automation require their own bindings and are outside this fixed graph.

## UI scope

No visible change. Existing editors, history commands and playback controls own the interaction. This change concerns audio delivery and diagnostics through the existing Output panel.

## Decisions

Use a bounded qualification step on the playback worker. Keep the ordinary startup for unsupported projects and engines. Negotiate `live-mixer-routing-v1` and verify the instance before accepting edits. The routing layout retains the Master Post processor from the fixed mixer profile. Submit the destination, chain and effect in one candidate bound to that exact startup. This keeps rapid insert and output edits together even when the worker skips an intermediate snapshot. A pre-Play capability refusal can still use fixed effects on an older sidecar. ProjectHistory owns the desired revision. The native session owns confirmed sound. An acknowledgement of preparation is insufficient to advance sound. Fence requests by document and performance, reconcile from the last confirmed base and stop on uncertain delivery. Stop, close and replacement retire work with the existing Player. Never restart an already audible performance automatically.

## Risks / Trade-offs

Restrict live coverage to a demonstrable profile. Measure the audible destination change, reject unavailable or cyclic routes, then restore the original output. Use a private null output and captured PCM. No physical device claim. Preserve the normal playback, editing and serialization tests.

## Constitution and license review

Original Rust within existing GPL-3.0-or-later components. Use the existing engine and Electron as behavioral references. Keep native calls outside the data and WASM layers. No new dependencies, distribution assets or notices.

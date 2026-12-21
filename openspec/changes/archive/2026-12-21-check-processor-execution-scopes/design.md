## Context

Processor execution needs per-family evidence through each supported attachment point.

## Goals / Non-Goals

Verify processor semantics in Electron and portable Rust including chain order at Score, group, layer and placement scope. Check native and WASM generation, controlled Python execution, inert presets, muted chains and explicit unsupported dependencies.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Ordered arithmetic — When two different scopes apply noncommuting operations, generated notes observe the Electron order.

Inactive chain — When a processor occurs only in an unused preset or muted placement, no host work is requested for it.

Missing dependency — When an active processor requires a missing scale or script runtime, generation fails explicitly without a partial result.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.

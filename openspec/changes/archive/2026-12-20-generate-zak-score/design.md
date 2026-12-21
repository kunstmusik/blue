## Context

The XML and editor can retain ZakLineObject but generation used to reject it.

## Goals / Non-Goals

Generate timed Zak channel writes, GEN07 tables and helper definitions without inserting a new zakinit. Compare authored channel, timing, clipping and phase with the Electron data implementation on native Rust and WASM.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Use the existing line generation path and typed channel identities. Preserve authored initialization, keep generated instruments distinct from authored instruments, and diagnose transforms where correct clipping cannot be represented.

## Risks / Trade-offs

Bounded segment — When a render range clips a positive duration line, the helper follows the corresponding source phases and never extends past the requested range.

Unrelated line — When a named global line resembles a Zak target, their generated instruments remain independent.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.

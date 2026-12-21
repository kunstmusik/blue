## Context

The arrangement menu and the actual patch can disagree about the insertion slot. Tests should reflect observable behavior.

## Goals / Non-Goals

Preserve the observed assignment order, numbering, identity and reference rules when adding, pasting or importing into the Orchestra. Compare all five instrument kinds and cover an occupied interval, Track and Mixer reservations, cancellation, replay and canonical reload.

## UI scope

No visible change. Only internal behavior and its verification change. Keep the existing desktop presentation.

## Decisions

Compare the Electron ArrangementContextMenu and the project patch at packages/blue-app/src/shared/project-editor/patch-document.ts, including the distinction between appending an Add and anchored import. Keep the existing typed command boundary.

## Risks / Trade-offs

No available slot — When a paste requires a numeric ID between contiguous assignments, the operation fails without changing the destination or clipboard.

Import at an anchor — When a valid import targets an existing row, the new row has an independent identity and undo restores the previous order.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.

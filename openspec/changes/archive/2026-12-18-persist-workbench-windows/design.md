# Phase 40 design

## Context

A musician should be able to restart Blue and recover the same panels and windows without modifying the open composition. Reset Windows needs a reliable way back when displays or working arrangements change.

## Electron UI reference

At `21c52466c`, inspected `packages/blue-app/src/renderer/components/workbench/WorkbenchShell.tsx`, `floating-origin.ts`, `packages/blue-app/src/renderer/stores/workbench-store.ts` and `specs/055-window-float-dock-parity/parity-review.md`. The Electron capture used a disposable pianoRoll.blue in the macOS dark theme at 100% zoom and 2× scale. Output left the parent for a separate 760 × 280 frame. Reset Windows retired it and brought the default editor and rails back. Compare the 1200 × 768 and 900 × 650 workbenches with the same GPUI session before and after reopening. Keep Kit’s header and the Rust project panel inventory.

## Decisions

Use a versioned local preference per compatible panel set. Keep placement, tab order, active members, splits, open docks and desired extents, minimized panels, closed slots and detached frames with their return origins. Use the stable panel names and resolve them only against the new project's own pane catalog. Use the current Kit layout as the source for topology. Evaluate dump/load but rebuild with DockLayout and live entities since the global registry-based load would create replacement views. Do not persist entity IDs, focus, transient slideouts, group zoom or application zoom.

Validate the complete shape, key uniqueness and bounds before any layout change. Store logical window coordinates and recover a visible rectangle on a connected display. Restore floating windows using the same guarded handoff, with safe in-window recovery on failure. Avoid recording partially restored layouts. Reset invalidates old handoffs and restores the default layout using the existing live views. Do not publish the application’s teardown as a preference. Coalesce updates, bound reads, stage and publish atomically through an ordered worker and drain at shutdown. Record preference failures without blocking project use.

Use the already locked Serde 1.0.230 with derive and serde_json 1.0.157 (MIT OR Apache-2.0, existing GPUI dependency inventory) directly from the desktop crate. No portable graph changes or external source incorporation.

## Risks and recovery

Keep a single project editor, history, pending draft and player. Only the owner may accept callbacks for live panels. Exercise loss of focus, stale requests, close and recovery. Roll back the desktop change independently of project data.

## Constitution and license review

Reviewed the UI, ownership and lifecycle boundaries before research and after design. Original GPL-3.0-or-later desktop code. Internal Electron serves as the behavioral and visual reference. Use the pinned Apache-2.0 GPUI and Kit APIs with existing notices. No imported source, assets or changes to project execution.

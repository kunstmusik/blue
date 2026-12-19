# Phase 39 design

## Context

A musician needs to keep an editor visible beside the score on a second native surface. Each panel still belongs to one project, including when a menu, shortcut or project change reveals it.

## Electron UI reference

Inspected `packages/blue-app/src/renderer/components/workbench/WorkbenchShell.tsx`, `floating-origin.ts`, `tab-command-state.ts` and `specs/055-window-float-dock-parity/parity-review.md`. The macOS Electron capture at `21c52466c` used the dark theme and disposable `examples/soundObjects/pianoRoll.blue` at 100% application zoom and 2× scale. From a 1200 × 768 project, Output opened in its own 760 × 280 native frame with 760 × 248 content, a tab header and no second transport. Window reveal focused it again. Reset removed the auxiliary frame. Compare with GPUI and check narrow geometry separately.

## Decisions

Give each child window a Kit root, dock, focus, activation listeners, application commands and overlays. Keep the existing pane entities and a weak link to their owner. Use the owning window for project commands and the hosting window for local editing. Revalidate the live owner and exact tab membership before transferring views. A failed open leaves the original layout usable. Retain per-panel origins with peers, index and neighboring split, and use a valid destination if a group disappears. Docks keep their desired sizes. Reset reassembles the existing panes.

Treat Dock and Dock Group as returns. A native frame close follows panel closability and inline validation. Keep pending project buffers alive. Reopening uses the project registry. Closing a project must clean up only its own children after the project guard succeeds. Ignore stale callbacks after a transfer, replacement or shutdown. Keep cross-launch layout storage for Phase 40.

## Risks and recovery

Keep a single project editor, history, pending draft and player. Only the owner may accept callbacks for live panels. Exercise loss of focus, stale requests, close and recovery. Roll back the desktop change independently of project data.

## Constitution and license review

Reviewed the UI, ownership and lifecycle boundaries before research and after design. Original GPL-3.0-or-later desktop code. Internal Electron serves as the behavioral and visual reference. Use the pinned Apache-2.0 GPUI and Kit APIs with existing notices. No imported source, assets or changes to project execution.

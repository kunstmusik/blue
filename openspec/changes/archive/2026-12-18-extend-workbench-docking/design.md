# Phase 38 design

## Context

Users need room for the score and editors, including when the destination edge is empty. Moving a tab or opening a rail must not manufacture a replacement session.

## Electron UI reference

Captured running macOS Electron at `21c52466c` using a clean profile and disposable `examples/soundObjects/pianoRoll.blue`, 1200 × 768 and 900 × 650 content at 2×, 100% zoom and dark theme. See `packages/blue-app/src/renderer/components/workbench/WorkbenchShell.tsx`, `tab-command-state.ts`, `auxiliary-layout.ts` and `styles/index.css`. Output moved via Move at both sides and bottom. Side width and lower height were 200 px, narrowing to 150 px. The blue-edged active tab, pin, 36 px bottom rail and 40 px side rails frame the score. A slideout overlays the editor above its rail. Use Kit tab movement, splitters, group fullscreen button and ellipsis menu, plus a draggable grip for singletons. Prefer stable size recovery to Electron’s observed small height drift on restore. Retain the Rust project details and Generated CSD, with no simulated Mixer.

## Decisions

Use the pinned Kit dock tree for panel order, layout changes, split sizes and group zoom. Keep editor tabs in the center by default. Preserve built-in tab drag and add edge destinations for auxiliary tabs and groups, using both a pointer and explicit commands. Recheck the owner, current tab group and permitted targets on drop. Cancel stale operations, window deactivation and Escape. Remember per-edge desired sizes independently of viewport clamps and app zoom. Leave group zoom before invalidating its group. One transient slideout at a time belongs to its current workbench. The chosen tab reuses the same pane in an overlay. Dismiss to its rail on an outside press and pin to restore. Keep the editor's binding valid during presentation changes. Explicit Reset clears presentation state and restores defaults. Native frames and cross-launch preferences follow separately.

## Risks and recovery

Keep a single project editor, history, pending draft and player. Only the owner may accept callbacks for live panels. Exercise loss of focus, stale requests, close and recovery. Roll back the desktop change independently of project data.

## Constitution and license review

Reviewed the UI, ownership and lifecycle boundaries before research and after design. Original GPL-3.0-or-later desktop code. Internal Electron serves as the behavioral and visual reference. Use the pinned Apache-2.0 GPUI and Kit APIs with existing notices. No imported source, assets or changes to project execution.

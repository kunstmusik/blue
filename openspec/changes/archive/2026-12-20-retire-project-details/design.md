## Context

Restore the Score width lost to duplicate controls and keep diagnostics accessible.

## Goals / Non-Goals

Remove Project details and Syntax from the panel registry and migrate saved layouts. Route title editing through Project Properties, selection through Score and warnings through Output. Check read-only projects, standalone sources, focus, save, docking and zoom. Preserve unrelated workflows and execution boundaries.

## Electron UI reference

`packages/blue-app/src/shared/workbench-menu.ts` and `packages/blue-app/src/renderer/components/workbench/WorkbenchShell.tsx` show Score and Project Properties across the center with no right pane open. Mixer and Output use the lower rail. Keep the working score editor below and open Score Object Properties at selection or by F3. Compared captures of the dark macOS renderer at 2× using advanced.blue with two adjacent phrases at 1200 × 768 (100%) and 900 × 650 (120%). The Electron reference is the maintained source at 1f4bd3d7a.

## Decisions

Preserve Generated CSD for read-only projects and make it available through Window when editing. Standalone Source is the document. Keep syntax status with engine output. Remove only retired identities when restoring valid layouts.

## Risks / Trade-offs

Guard commands by document and frame. Check dismissal, stale selections and saved state when changing layouts.

## Constitution and license review

Original code in existing license scopes. No new runtime, build or packaging dependencies, Node launches, helper services or assets. Existing notices apply.

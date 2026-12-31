## Context

A single-row workspace cannot reorder or remove a dependency group atomically.

## Goals / Non-Goals

Offer range and toggle selection, grouped up and down movement and guarded removal in the project and embedded UDO workspaces. Exercise noncontiguous and boundary selections, surviving callers, stale keys, pending code and history in each owner.

## Electron UI reference

Use packages/blue-app/src/renderer/components/workbench/panels/udo/UdoWorkspacePanel.tsx at 93bbd2bc3. The Phase 76–81 baseline shows ordered definitions beside the source tabs. Preserve the row highlight and existing push controls. Compare dark macOS screenshots at 1200×768 at 100% zoom and 900×650 at 120% zoom on a 2× display. Record differences and distinguish native focus checks from headless behavior.

## Decisions

Validate against the complete proposed list before publication. Project owners use one typed inverse. An effect draft keeps its own staged operations until accepted. Keep source preview independent of runtime compilation.

## Risks / Trade-offs

Reorder — When several rows move together, their relative order and identities survive undo and redo.

External caller — When a surviving definition depends on one of the selected definitions, removal is rejected without a partial edit.

Single-row operations — When a multiple selection is active, commands requiring one source cannot consume an arbitrary member.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.

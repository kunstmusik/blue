## Context

An existing source or BSB instrument should be reusable on the Score without retyping it.

## Goals / Non-Goals

Offer guarded conversion of one eligible Python or External placement and paste a copied BlueSynthBuilder instrument as an independent Machine on a compatible layer. Test private identities, preset links, placement time, original restoration, cancellation and stale menus.

## Electron UI reference

At f22daf764 use packages/blue-app/src/renderer/components/workbench/panels/score/layer-groups/ScoreTimeCanvasContextMenus.tsx and ScoreTimeCanvas.tsx for command placement and eligibility. The Phase 121 dark Score menu screenshot baseline at 1200×768 (100% zoom) and 900×650 (120%) on a 2× display shows conversion before alignment and time commands. Capture the updated GPUI menu at both sizes. Preserve disabled states where possible, document host-dependent commands and differences for unsupported Track destinations.

## Decisions

Use typed selection operations, the existing instrument transfer and destination revalidation. Build the private instrument before publishing it. Keep the command inactive for incompatible resources. Compare packages/blue-app/src/main/unified-library/project-adapter.ts and the shared Score patch.

## Risks / Trade-offs

Script conversion — When the selected placement remains current through confirmation, its script becomes Machine source and no script is executed.

Cancelled conversion — When the confirmation is dismissed or stale, the Score and history remain unchanged.

Instrument transfer — When a BSB instrument is pasted twice, each Machine has independent controls and UDO identities with no new mixer routes.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.

## Context

Phase 235. The Output view needs to follow new messages without disturbing a composer reading earlier ones. Score keyboard and palette claims need observable evidence.

## Decisions

Inspect the actual reference controls and interaction before design changes. Use the existing log identity to distinguish appends from replacement or clearing. Preserve reading position, verify selection, keyboard copy and resume when the user returns to the end. Never generate fake diagnostics. Compare palette states and keyboard navigation of the Score controls with the reference. Keep native and physical gaps explicit in audit-populated-panel-commands.

## Electron UI reference

Use the existing macOS dark captures in openspec/specs/desktop-workbench/visual-audit.md and packages/blue-app/src/renderer/components/workbench/WorkbenchShell.tsx at ffe494e14, 2× at 1200×768 and 900×650, 100% and 120%. Compare the Score above Output, toolbar order, icons and enabled, selected, disabled and focus colors. Use the canonical Body and monospaced text roles for application and log content.

## Constitution and license review

Original Blue work under the existing project terms. No third-party source or assets incorporated. No new runtime, build or packaging dependencies, Node requirement, helper expansion or native service. Preserve the release default, project XML, history and execution permissions. Use Electron for visual comparison and keep authored content independent of application styles.

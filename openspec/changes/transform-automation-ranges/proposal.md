# Phase 70 — Multi-line transforms

## Why

Composers need to move or stretch automation across rows while optionally keeping score placements and audio clips aligned. Doing either half of the edit separately risks changing the timing relationship.

## What Changes

- Add a Multi Line marquee and move and scale gestures over eligible rows, with optional Shift-selected placements.
- Publish participating curves and explicitly selected placements as one reversible edit. Add stable, document-local clip targets where required to edit mixed Track rows.
- Use updated committed state on explicit replay and render. Active engine reconciliation is scoped to later changes. The existing Score clipboard remains the clipboard entry point.

## Capabilities

### Modified Capabilities

- `project-editing` — Add atomic transformations of automation lines and their explicitly included placements.
- `desktop-workbench` — Add Multi Line range selection and joint previews and edits.

## Impact

The portable score model and identity index, WASM and JS, and the GPUI timeline are affected. Clip and automation XML keep their existing canonical forms. The plan calls for original code and uses Electron and Java as behavioral references. No new dependency or bundled asset is planned.

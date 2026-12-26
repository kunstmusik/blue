## Implementation

- [ ] 1.1 Capture fresh Electron and pre-fix GPUI views using the design matrix. Record directions, dimensions, representative long titles and active states, and reproduce the horizontal side labels.
- [ ] 1.2 Add failing geometry and interaction tests for opposite directions, measured lengths, restore placement, zoom, overflow, scroll clipping and unchanged horizontal bottom behavior. Prove rotated rendering with the pinned stack and inspect actual glyphs before integration.
- [ ] 1.3 Update side buttons in `workbench/rail.rs` using the shared label mapping, scalable dimensions and existing button semantics. Verify both ends, gaps, focus, hover, active and accessible states, including after scrolling and resizing.
- [ ] 1.4 Exercise toggle, outside dismissal, pin, restore group, move between all three edges, minimize again, layout reload and reset. Check order, panel identity, pending edits, stale targets and unchanged project history.

## Delivery

- [ ] 2.1 Checks — Run focused `pnpm rust:ui:test rail`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Record unavailable platform checks.
- [ ] 2.2 Licensing — Confirm the renderer, fonts, dependencies, Node boundary and notices match the design.
- [ ] 2.3 Review — Obtain independent review of the integrated rendering and hit testing, resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and the parity inventory with results, differences and remaining limits.
- [ ] 2.5 Visual — Compare fresh matched Electron and post-fix GPUI screenshots with the pre-fix views at normal and constrained sizes, 100% and increased zoom. Inspect both side directions, keyboard focus through overflow, slideout, bottom rail and reset. Record 1× and 2× glyph checks separately.

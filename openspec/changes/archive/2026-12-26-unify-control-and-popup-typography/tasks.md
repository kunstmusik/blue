## Implementation

- [x] 1.1 Record current Electron and pre-change GPUI captures and measurements in the design. Recheck source and role assignments.
- [x] 1.2 Test + Add and common checkbox, radio, select and dropdown values against Kit overrides. Apply shared styling at the owning text child.
- [x] 1.3 Exercise ordinary, checked, disabled, danger and submenu branches, long labels, keyboard scrolling, Escape and pointer activation.
- [x] 1.4 Verify BSB designer chrome, UDOs, Project Properties, Libraries, Tracker, Clips, Piano Roll, Markers and MIDI import. Keep authored metrics intact.

## Delivery

- [x] 2.1 Checks — Run focused `pnpm rust:ui:test` cases, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm fonts, imports, Node boundary, dependencies and notices match the design.
- [x] 2.3 Review — Obtain independent adversarial review of integrated metrics, accessibility and behavior. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and `openspec/electron-parity.md` with measurements, differences and open checks. Update `docs/typography.md` for any exception or policy changes.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at normal and constrained sizes, 50%, 100%, 200% and 300% zoom. Check 1× and 2×, contrast, clipping, focus, keyboard and pointer alignment. Record unavailable cases separately.

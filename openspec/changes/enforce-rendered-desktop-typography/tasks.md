## Implementation

- [ ] 1.1 Record current Electron and pre-change GPUI captures and measurements in the design. Recheck source and role assignments.
- [ ] 1.2 Prove a nested override fails an ordinary rendered test. Check the baseline states, scaled metrics, Headline Bold and authored BSB bounds.
- [ ] 1.3 Align both Score layouts, menu options and shortcuts, and both tab title paths. Verify focus, click, close, scroll and keyboard dispatch.
- [ ] 1.4 Check rail glyphs and document the narrow weight exception or restore an approved weight.

## Delivery

- [ ] 2.1 Checks — Run focused `pnpm rust:ui:test` cases, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [ ] 2.2 Licensing — Confirm fonts, imports, Node boundary, dependencies and notices match the design.
- [ ] 2.3 Review — Obtain independent adversarial review of integrated metrics, accessibility and behavior. Resolve findings and rerun affected checks.
- [ ] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and `openspec/electron-parity.md` with measurements, differences and open checks. Update `docs/typography.md` for any exception or policy changes.
- [ ] 2.5 Visual — Compare matched Electron and GPUI screenshots at normal and constrained sizes, 50%, 100%, 200% and 300% zoom. Check 1× and 2×, contrast, clipping, focus, keyboard and pointer alignment. Record unavailable cases separately.

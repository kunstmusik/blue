## Implementation

- [x] 1.1 Inspect packages/blue-app/src/renderer/components/workbench/panels/orchestra/bsb/BSBInterfaceCanvas.tsx and capture the reference states in design.md before implementation.
- [x] 1.2 Extend bsb/layout/tests.rs for nested undersized groups, regular, bold italic and missing fonts. Probe first and last member interiors, adjoining edges, padding and clipping after scrolling. Compare both rendering and actual targets.
- [x] 1.3 Correct only demonstrated disagreement between layout, paint and gesture targeting in workbench/bsb. Keep identical fixture coordinates for the before and after checks.
- [x] 1.4 Test drag, cancellation on zoom, preset recall, linked replacement values, one undo per accepted action, save/reopen and next CSD. Record native face and physical pointer results per OS in openspec/specs/rust-development/platforms.md, separating simulated results.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Separate simulated, physical and engine results by platform.
- [x] 2.2 Licensing — Check source provenance and confirm dependency inventories, notices and packaging are unchanged.
- [x] 2.3 Review — Obtain independent adversarial review of the final scenario, failure recovery, new Node requirements and expanded helper responsibilities. Resolve findings and rerun affected tests.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and `openspec/electron-parity.md` with fixtures, results, limitations and follow-ups.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes, scale, zoom, theme and states from design.md. Record differences and retest fixes.

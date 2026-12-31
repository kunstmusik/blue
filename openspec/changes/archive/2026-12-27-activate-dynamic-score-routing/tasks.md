## Implementation

- [x] 1.1 Trace Electron and existing Rust routing. Exercise the pre-change failure at the desktop seam.
- [x] 1.2 Classify route-only commands through undo and redo without changing fixed playback policy.
- [x] 1.3 Enable qualified admission, route-owned changes, control barriers and deferred fallback. Verify refusal, unequal owners, rapid edits and shutdown.
- [x] 1.4 Measure a held stereo source through desktop edits and compare with host reference levels. Distinguish typed setup from actual UI exercises.

## Delivery

- [x] 2.1 Checks — Run the focused Mixer cases, applicable silent audio checks, `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and git diff --check.
- [x] 2.2 Licensing — Check existing Blue assets and unchanged dependency, packaging and notice scope.
- [x] 2.3 Review — Independently challenge gesture classification, compiled controls, projection, active pass identity, refusal and cancellation. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record verified scope and limitations in `openspec/specs/desktop-workbench/evidence.md` and `openspec/specs/project-editing/evidence.md`, the roadmap, gesture matrix and parity inventory.

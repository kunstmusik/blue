## Implementation

- [x] 1.1 Compare Electron FR-013 with measured native inverse storage and select both limits.
- [x] 1.2 Account for retained records, selection and both directions. Exercise whole-action eviction, replay, branching, checkpoints, Freeze and unsaved projects.
- [x] 1.3 Preflight oversized changes and verify cancellation, approval, competing actions and replay authority.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm GPL desktop, portable code and any dependency or notice impacts.
- [x] 2.3 Review — Resolve independent review findings and repeat affected checks.
- [x] 2.4 Evidence — Record native measurements, policy, checks and open limits in `openspec/specs/project-editing/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots of the native decision prompt and document unverified comparisons.

## Implementation

- [x] 1.1 Protect rejected files independently while preserving session updates and explicit reset.
- [x] 1.2 Report restore failures once from the owning workbench, including recovered floating panels.
- [x] 1.3 Test notices, recovery, profile isolation, explicit reset and shutdown.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm unchanged license scope, dependencies and inventories.
- [x] 2.3 Review — Resolve independent review findings and repeat affected tests.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/desktop-workbench/evidence.md`, the inventory and the roadmap.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots of recovered layouts and record the additional desktop notice. [Phase 398 comparison](../../../../apps/blue/audit/panels.md#layout-recovery) at both sizes.

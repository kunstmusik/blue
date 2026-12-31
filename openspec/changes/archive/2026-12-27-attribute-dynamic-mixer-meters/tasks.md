## Implementation

- [x] 1.1 Trace Electron subscriptions and the native emission and scaling contract.
- [x] 1.2 Validate matching observations through removal, stale events and restoration, retaining the stock layout.
- [x] 1.3 Verify desktop ownership, peak clearing, stop and replay, and measured silent-engine levels at unity and non-unity full scale.

## Delivery

- [x] 2.1 Checks — Run the focused Mixer cases, applicable silent audio checks, `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and git diff --check.
- [x] 2.2 Licensing — Check existing Blue assets and unchanged dependency, packaging and notice scope.
- [x] 2.3 Review — Independently challenge event validity, slot reuse, holds, gain normalization and replay. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record verified scope and limitations in `openspec/specs/host-execution/evidence.md` and `openspec/specs/desktop-workbench/evidence.md`, the roadmap, gesture matrix and parity inventory.
- [x] 2.5 Visual — Compare matched Electron and GPUI captures of the source, Subchannel and Master meters. Record available checks and remaining platforms separately.

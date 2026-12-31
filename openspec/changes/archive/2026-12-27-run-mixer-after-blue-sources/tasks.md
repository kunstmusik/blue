## Implementation

- [x] 1.1 Reproduce the old ordering and trace Electron and Csound numbering.
- [x] 1.2 Emit and validate a consistent final Mixer address on each relevant generation path.
- [x] 1.3 Compare dense and sparse output, guard reservations, and measure onset against a known reference.
- [x] 1.4 Audit changed text and hashes for all 77 bundled originals, without executing project scripts.

## Delivery

- [x] 2.1 Checks — Run the focused Mixer cases, applicable silent audio checks, `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and git diff --check.
- [x] 2.2 Licensing — Check existing Blue assets and unchanged dependency, packaging and notice scope.
- [x] 2.3 Review — Independently challenge sparse and mixed declarations, reservations and aliases, stale companion headers and unsupported output changes. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record verified scope and limitations in `openspec/specs/csd-generation/evidence.md`, the roadmap, gesture matrix and parity inventory.

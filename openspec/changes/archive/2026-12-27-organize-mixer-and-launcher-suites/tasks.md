## Implementation

- [x] 1.1 Record both test lists and current filters immediately before the move.
- [x] 1.2 Extract the suites and preserve the existing test paths and fixtures. Update contributor guidance.
- [x] 1.3 Remove the race between parallel silent captures and verify a pre-existing directory is left untouched.
- [x] 1.4 Compare discovery, run existing filters, verify the desktop and check the host.

## Delivery

- [x] 2.1 Checks — Run the focused Mixer cases, applicable silent audio checks, `pnpm rust:ui:verify`, `pnpm rust:verify`, `pnpm test`, `pnpm lint`, `pnpm spec:check` and git diff --check.
- [x] 2.2 Licensing — Check existing Blue assets and unchanged dependency, packaging and notice scope.
- [x] 2.3 Review — Independently check filter stability, fixture paths, runtime visibility and cleanup ownership. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record verified scope and limitations in `openspec/specs/rust-development/evidence.md`, the roadmap, gesture matrix and parity inventory.

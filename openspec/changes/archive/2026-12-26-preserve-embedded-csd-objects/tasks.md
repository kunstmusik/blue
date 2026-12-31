## Implementation

- [x] 1.1 Verify both Electron forms, shared timing and the class-specific writer. Preserve the typed payload. Guard unsupported compilation.
- [x] 1.2 Compare standalone, nested and project cases, malformed replacements, retained fields and canonical reloads on native Rust and WASM.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:verify`, `pnpm spec:check`, `pnpm lint` and `git diff --check`.
- [x] 2.2 Licensing — Review original code and synthetic fixtures with unchanged notices.
- [x] 2.3 Review — Obtain independent adversarial review of retention, execution boundaries, malformed cases, Node and helper scope.
- [x] 2.4 Evidence — Record reference results and limitations in `openspec/specs/project-xml/evidence.md` and run `pnpm spec:ready preserve-embedded-csd-objects` before archive.

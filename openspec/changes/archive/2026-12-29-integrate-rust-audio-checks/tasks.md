## Implementation

- [x] 1.1 Call the same audio workflow independently from each desktop entry point, retaining manual dispatch, existing coverage and permissions.
- [x] 1.2 Exercise both exact Rust loopback cases on the three acoustic targets and preserve native and compatibility checks.
- [x] 1.3 Reject missing or duplicate workflow calls, skipped targets, ineffective checks and unsafe permissions with mutation tests.

## Delivery

- [x] 2.1 Checks — Run workflow validation and tests, `pnpm test:governance`, `pnpm spec:check` and `git diff --check`. Separate local and hosted evidence.
- [x] 2.2 Licensing — Verify existing tools, dependencies and package contents against the design.
- [x] 2.3 Review — Resolve independent review findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/rust-development/evidence.md` and the platform inventory with outcomes and remaining checks.

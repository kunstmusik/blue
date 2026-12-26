## Implementation

- [x] 1.1 Classify pass errors by reason and count with backward compatible handling and tests for replaced runs and unrelated failures.
- [x] 1.2 Exercise persistence failure and recovery across preferences, preserving each writer’s ordering contract.
- [x] 1.3 Run applicable shared engine, host and desktop checks and record native platform limits.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Verify provenance and dependencies against the design.
- [x] 2.3 Review — Independently review the integrated change, including failure cases and the Node boundary. Resolve findings and repeat affected checks.
- [x] 2.4 Evidence — Record results and limitations in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare the matched captures of surrounding desktop content and identify native dialog checks that remain unobserved.

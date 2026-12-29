## Implementation

- [x] 1.1 Verify launcher units, frozen commands and named desktop and portable tests on Linux.
- [x] 1.2 Add the Windows desktop check and guard its order, invocation and explicit success evidence.
- [x] 1.3 Confirm the hosted Windows run executes the launcher units and named desktop test. See Phase 353 Windows launcher verification in rust-development evidence.

## Delivery

- [x] 2.1 Checks — Run `pnpm verify:release-workflows`, `node --test scripts/validate-release-workflows.test.mjs`, `pnpm test:governance`, `pnpm lint`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm existing dependencies and unchanged distribution scope.
- [x] 2.3 Review — Resolve independent review findings and repeat the relevant checks.
- [x] 2.4 Evidence — Update `openspec/specs/rust-development/evidence.md` and roadmap. Keep portable Windows provisioning separate.

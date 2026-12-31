## Implementation

- [x] 1.1 Move the substantial live tests to an ordinary sibling test module and preserve the existing test names. Document why a lock over unit may be acquired after interruption when the caller validates all filesystem state again.
- [x] 1.2 Keep mutable permission, document and playback state fail-closed. Test a poisoned stateless lock, cleanup, revalidation of a changed destination and safe retry.

## Delivery

- [x] 2.1 Checks — Compare all discovered and ignored tests. Exercise the affected import and live cases. Run `pnpm rust:ui:verify` and check applicable guidance. Run `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Check scope and continued attribution.
- [x] 2.3 Review — Resolve independent review findings and repeat affected checks.
- [x] 2.4 Evidence — Record results and limitations in `openspec/specs/rust-development/evidence.md` and update the roadmap.

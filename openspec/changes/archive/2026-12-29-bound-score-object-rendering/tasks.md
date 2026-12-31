## Implementation

- [x] 1.1 Profile the existing dense edit and record the baseline.
- [x] 1.2 Bound control construction while preserving lane, hit and gesture ownership.
- [x] 1.3 Verify work counts, scrolling, input and history. Compare optimized timings without adding a timing gate.

## Delivery

- [x] 2.1 Checks — Run focused timeline tests, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Check the integrated diff for dependencies, assets and distribution changes.
- [x] 2.3 Review — Resolve independent adversarial findings on bounds, gestures, stale input and evidence.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` and the roadmap with results and limitations.

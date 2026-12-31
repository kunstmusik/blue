## 1. Confirmed amount

- [x] 1.1 Prove only an amount change and preserve the original owner and retained curve.
- [x] 1.2 Submit a single private amount through the existing serial worker. Check stale and refused updates.
- [x] 1.3 Verify history and the stereo ramp including later reassignment.

## Delivery

- [x] 2.1 Checks — Run scripted routing and guarded captures, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Confirm existing Rust scope, fixtures and notices.
- [x] 2.3 Review — Independently challenge control ownership, error handling, evidence and Node boundaries. Resolve findings and retest.
- [x] 2.4 Evidence — Update `openspec/specs/host-execution/evidence.md`, roadmap, parity and gesture matrix.

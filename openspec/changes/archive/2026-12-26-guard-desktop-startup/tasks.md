## 1. Lifecycle

- [x] 1.1 Observe launch windows and unwind total failure without closing healthy windows.
- [x] 1.2 Gate and retire control services, including late credential callbacks.
- [x] 1.3 Bound signal termination and test isolated delivery, failed startup and cleanup.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:test lifecycle::`, `pnpm rust:ui:test launch::`, `pnpm rust:ui:verify` and `pnpm spec:check`. Distinguish platform gaps.
- [x] 2.2 Licensing — Check shifted direct edges against `pnpm rust:licenses gpui` and the existing inventory.
- [x] 2.3 Review — Independently review startup rollback, stale callbacks, shutdown bounds, unchanged Node boundary and platform behavior. Resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record results in `openspec/specs/desktop-workbench/evidence.md` and platform coverage in `openspec/specs/rust-development/platforms.md`.

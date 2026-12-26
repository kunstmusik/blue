## 1. One-shot ownership

- [x] 1.1 Require verified process ownership on GPUI standalone and staged render commands, preserve meter endpoints and independent CLI use.
- [x] 1.2 Verify live, invalid and abruptly lost owners with silent disposable fixtures. Check shared managed server behavior separately.
- [x] 1.3 Cover prepared Track rendering and fixed Score fallback. Exercise release assertions and distinguish owner loss from natural completion.

## Delivery

- [x] 2.1 Checks — Run focused native and GPUI tests, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`. Record platform limits.
- [x] 2.2 Licensing — Check actual changes against the design, dependencies and notices.
- [x] 2.3 Review — Obtain independent review of parent identity, cancellation, thread lifetime and compatibility, resolve findings and rerun affected checks.
- [x] 2.4 Evidence — Record results and limitations in `openspec/specs/host-execution/evidence.md`.

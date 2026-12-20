## 1. Implementation

- [x] 1.1 Implement a feature-gated input service with opaque identity, loss and overflow handling and connection retirement.
- [x] 1.2 Connect the opt-in GPUI feature to managed Project Audio and test stale sessions and held releases.
- [x] 1.3 Verify distribution, platform and no-feature boundaries. Add native CI checks and record hardware and OS gaps.

## Delivery

- [x] 2.1 Checks — Run focused tests, `pnpm rust:verify`, `pnpm rust:ui:verify`, `pnpm spec:check` and `git diff --check`.
- [x] 2.2 Licensing — Review distribution scope and existing notices.
- [x] 2.3 Review — Resolve independent adversarial findings and rerun affected checks.
- [x] 2.4 Evidence — Update `openspec/specs/desktop-workbench/evidence.md` with results and limitations.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at both sizes, identifying any native UI outside renderer capture.

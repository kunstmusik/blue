## 1. Compatibility

- [x] 1.1 Upgrade both apps/blue-gpui pins and verify the lockfile and asset provenance.
- [x] 1.2 Verify prompt, window, editor, IME, menu, keyboard and style regressions with headless GPUI.
- [x] 1.3 Run the full desktop suite and resolve integration failures.

## Delivery

- [x] 2.1 Checks — Run the relevant focused suites, `pnpm rust:licenses`, `pnpm spec:check` and `git diff --check`. Run full desktop and portable verification at integration.
- [x] 2.2 Licensing — Reconcile both Cargo inventories and packaged notices with the design.
- [x] 2.3 Review — Independently review the integrated changes, check for new Node requirements or helper responsibilities and rerun checks for corrections.
- [x] 2.4 Evidence — Record results and limits in `openspec/specs/rust-development/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI Score Object Editor screenshots at both sizes.

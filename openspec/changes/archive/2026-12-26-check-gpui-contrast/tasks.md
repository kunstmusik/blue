## 1. Desktop color checks

- [x] 1.1 Test the applied theme and custom states under apps/blue-gpui/src/style with known failing pairs and compositing cases. Confirm CI runs the checks.
- [x] 1.2 Correct measured failures in apps/blue-gpui/src/style.rs and verify structural and authored colors remain separate.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:test style::`, locked desktop checks, strict OpenSpec and whitespace validation.
- [x] 2.2 Licensing — Confirm no dependencies, asset or notice changes.
- [x] 2.3 Review — Independently check pair bindings, failure cases, Node and helper boundaries and rerun affected tests.
- [x] 2.4 Evidence — Record measures, scope and gaps in `openspec/specs/desktop-workbench/evidence.md`.
- [x] 2.5 Visual — Compare matched Electron and GPUI screenshots at normal and constrained widths and zoom.

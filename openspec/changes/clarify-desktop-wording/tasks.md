## 1. Wording

- [x] 1.1 Separate display choices and counts from project values and names.
- [x] 1.2 Align command and prompt text and console transcript comments.
- [x] 1.3 Exercise display values, action bindings and preserved technical values.

Focused GPUI checks on Apple silicon passed 211 tests, including chooser commands, serialized defaults, marker labels, authored names, count grammar, transcript comments and the existing Subchannel regression. One opt-in engine and WAV case remained ignored. Matched visual verification is still open.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify` and `pnpm spec:check`.
- [x] 2.2 Licensing — Check the original work against existing licenses and notices.
- [x] 2.3 Review — Independently review text, owner and format preservation and retest corrections.
- [x] 2.4 Evidence — Record results in `openspec/specs/desktop-workbench/evidence.md`.
- [ ] 2.5 Visual — Compare matched Electron and GPUI screenshots and document intentional differences. [Orchestra and Python](../../../apps/blue/audit/panels.md#controls) are covered. Check native menu wording and the remaining permission and error prompts separately.

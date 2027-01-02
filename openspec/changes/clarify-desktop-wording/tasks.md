## 1. Wording

- [x] 1.1 Separate display choices and counts from project values and names.
- [x] 1.2 Align command and prompt text and console transcript comments.
- [x] 1.3 Exercise display values, action bindings and preserved technical values.
- [x] 1.4 Exercise malformed Open and Revert through [rendered fallback prompts](../../specs/desktop-workbench/evidence.md#malformed-project-warnings), including keyboard dismissal, draft preservation and batch continuation.

Focused GPUI checks on Apple silicon passed 211 tests, including chooser commands, serialized defaults, marker labels, authored names, count grammar, transcript comments and the existing Subchannel regression. One opt-in engine and WAV case remained ignored. Native menu and system prompt verification remains open.

## Delivery

- [x] 2.1 Checks — Run `pnpm rust:ui:verify` and `pnpm spec:check`.
- [x] 2.2 Licensing — Check the original work against existing licenses and notices.
- [x] 2.3 Review — Independently review text, owner and format preservation and retest corrections.
- [x] 2.4 Evidence — Record results in `openspec/specs/desktop-workbench/evidence.md`.
- [ ] 2.5 Visual — Compare matched Electron and GPUI screenshots and document intentional differences. [Orchestra and Python](../../../apps/blue/audit/panels.md#controls) are covered. Check native menu wording, system prompts and other project error paths separately.
- [x] 2.5a Compare [Project Information and the MIDI error](../../../apps/blue/audit/dialogs.md#permissions-and-import-errors) at two widths. Inspect GPUI-only permission wording and Withdraw rows separately.

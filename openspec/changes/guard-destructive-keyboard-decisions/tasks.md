## 1. Implementation

- [x] 1.1 Inspect real GPUI macOS sheet assignments before changing keyboard handling.
- [x] 1.2 Share semantic decisions and keep Revert initially on Cancel.
- [x] 1.3 Exercise original actions, keyboard and pointer decisions, stale edits and owner loss.

## 2. Verification

- [x] 2.1 Record the [native inspection and limits](../../../docs/confirmation-dialogs.md#phase-379-native-inspection) and validate the scoped change. The focused GPUI suite passed 140 tests after covering overlapping Escape and detached switch owner loss with five opt-in engine cases ignored.
- [ ] 2.2 Verify active native keyboard delivery on unlocked desktops.
- [x] 2.2a Reproduce the [packaged Linux failure](../../specs/desktop-workbench/evidence.md#phase-405-linux-decision-prompts-and-output) and repeat decisions with the rebuilt executable. Verify the marker and project after every decision.
- [x] 2.2b Repeat all eight cases with the [unmodified Debian payload](../../specs/desktop-workbench/evidence.md#phase-405-linux-decision-prompts-and-output) at 0b1ac7816.

## Delivery

- [x] 3.1 Checks — Run `pnpm rust:ui:verify` and `pnpm spec:check` on the integrated desktop.
- [x] 3.2 Licensing — Confirm original GPUI changes reuse existing dependencies and assets without new notice requirements.
- [x] 3.3 Review — Independently review the integrated keyboard and owner guards, resolve findings and rerun affected tests.
- [x] 3.4 Evidence — Record verification and native coverage limits in `openspec/specs/desktop-workbench/evidence.md`.
- [ ] 3.5 Visual — Compare matched Electron and GPUI screenshots of the pending edits and Revert prompts and record deliberate differences. [GPUI Revert only](../../../apps/blue/audit/dialogs.md). Native sheet comparisons remain open.

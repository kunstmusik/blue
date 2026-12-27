## Context

At `de1075df6`, Electron's `packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx` handles dropping a library effect into a specific chain. `packages/blue-app/src/main/live-mixer-reconciliation.ts` reconciles processor revisions separately from parameter and automation ownership. The [historical live effects spec](../../../specs/130-live-mixer-effects/spec.md) informs the workflow. Rust uses its existing typed transfer, history and managed Score pass. [Existing delay evidence](../../specs/host-execution/evidence.md#phase-263-live-delay-adoption) covers the processor lifecycle and [simulated automation](../../specs/desktop-workbench/evidence.md#phase-264b-confirmed-automation-handoff) covers writer refusal.

## Decisions

1. Keep ordinary headless coverage. Opt in to a disposable user library and a captured running project. Drag into empty Master Post. Use revision and pass identity plus the sample clock to locate wet and dry windows. Undo to clean and Redo, then branch by transferring the same item again. Require a new identity and a fresh first echo. The existing host exercise remains the independent continuous reference across feedback and transitions.
2. Use a separate bound Master Post gain study. Drive typed edits through the same reconciliation the desktop uses. Measure the held tones in both lanes, check the manual preview loses authority, then measure a new manual value and restore clean state. Separate named simulation cases cover rejection because a healthy engine should accept this supported path.
3. A failed adoption, silent replay, or wrong owner must fail the test. Preserve worker identity, prior audio and observable project history. End each pass, retire its temporary profile and recordings, and stop on a bounded deadline. No devices or production profiles. Distinguish controls exercised through the GUI from typed host commands.

## UI scope

No visible change. The transfer reuses the existing library row and drop target. The writer check uses the engine boundary. No new typography, control or window.

## Constitution and license review

Original verification code in the existing GPL-3.0-or-later desktop scope. Existing Blue fixtures and the existing disposable library test infrastructure only. No new runtime, build or packaging dependency, Node requirement, helper responsibility, licensed asset, native binding, production grant, wire format or notice change. Script and physical-device execution stay disabled. Preserve the independent desktop build and report platform limits explicitly.

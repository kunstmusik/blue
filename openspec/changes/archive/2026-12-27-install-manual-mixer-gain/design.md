## Context

Electron `packages/blue-app/src/main/live-mixer-reconciliation.test.ts` around line 639 and `live-routing-bindings.test.ts` around line 111 reconcile current bindings. Rust qualifies a startup gain with a writer. A processor added later has no such writer. The effect's parameter identity alone cannot identify a live target.

## Goals and limits

Install one recognized manual stereo gain on Master Post in an otherwise empty processor bank. Prove an authored initial value, one committed edit and history reconciliation in the host. Leave moving, copies, automated or multiple controls, interface preview and continuous desktop gestures for follow-ups. Preserve existing startup behavior and keep Master last.

## Decisions

Use the portable gain qualification and carry the scalar separately from the immutable binding. Require an exact entry, definition, widget and parameter match with the confirmed owner for a retained write. Use the host's existing trusted numeric processor and bounded publication mechanism. Reject mismatched owners and malformed candidates before publication. Neither a pending image nor a rejected candidate owns the sounding processor. Retire through the existing removal path. Pass replacement discards any authority. Revert to deferral on unsupported configurations without bypassing the running processor.

## Verification and risks

Test stale keys, changed bindings, outside-domain values, refusal and ordinary unbound processors. Compare controlled silent stereo output before and after receipt, including gain ramp and Undo, using the real engine. Preserve native, WASM and Electron comparisons. No device or timing claim.

## UI scope

No visible change. Verify portable and host behavior directly and ensure the desktop queue tracks the confirmed scalar independently of the processor definition. The following desktop integration must check the actual interface, preview and stale replies.

## Constitution and license review

Original Rust in the existing GPL-3.0-or-later scope. No new libraries, copied source, operating system services, permissions, Node responsibilities, engine ABI, packaging or license notice changes.

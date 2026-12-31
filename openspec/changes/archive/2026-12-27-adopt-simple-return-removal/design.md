## Context

At `dc1546e73`, Electron exercises `removeSubChannel` in `packages/blue-app/src/main/live-routing-workflow.integration.test.ts`. The historical [routing contract](../../../specs/132-dynamic-mixer-routing/spec.md) requires separate incoming contributions at Master and a single 10 ms correction. Rust already changes the saved destinations atomically. Its fixed stereo companion intentionally pins the live path through a missing bus. [Phase 265](../../specs/host-execution/evidence.md#phase-265-send-and-return-audio) tested the resulting difference on reload.

## Decisions

1. Start with the sole empty return of a compatible stereo Score. Preserve the identity and terminal destination of that return, the other strip owners, every Send writer, and any independent paths. Exclude uncertain direct bus writes, processor state, mixed topology edits and protected paths. Do not infer a safe opening from a project lacking a mute after deletion.
2. Keep the original slot silent while detached. There are no inserts, outgoing Sends, direct writers or stored audio to retire on that slot. Retaining inert storage avoids resizing the native schedule during a pass. A fresh return has no claim to it. Stateful retirement and allocating a new running strip remain outside this change.
3. The portable planner marks a specific removal. Repeated reads for its revision must agree. Validate against the preceding confirmed graph and mute ownership during desktop and host resolution. A speculative graph, refused edit or delayed preview must not open a path. Preserve control barriers and avoid implicit retries. Typed history owns the edit independently of the result.
4. Use the existing route publication to change the direct and Send destinations in one step. Measure the boundary and both channels on a held tone, Undo and Redo, with a separate saved-state reference. Keep reloaded audio and actual live transition evidence distinct.

## Delivery order and refusal

Keep the qualified proposal with its queued revision. Preserve its place and that of protected gate, tap and routing actions under pressure. A newer amount cannot substitute for the event that authorizes the transfer. The desktop and the host independently remember whether this pass actually transferred the paths. Undo can restore those paths only after confirmation. The destination names in a saved project or the current graph alone cannot prove that the transition was accepted.

Use the last confirmed gates, mutes, Send positions, amounts and destinations to resolve later unrelated actions. Preserve these protections after restoring the return and adding another bus. For an intentional opening, validate the preceding Solo path using its previous destinations. Refuse changed ownership on a second resolution of the same candidate. Retain the existing bounded control queue and session fences.

## UI scope

No visible change. This affects the sound of existing Mixer removal, Undo and Redo gestures. The controls, layout and styling are unchanged. The desktop coordinator uses the existing feedback for deferred or refused changes.

## Constitution and license review

Original Rust in the current GPL-3.0-or-later workspaces using Blue's existing test material. Electron is a behavior reference. No copied third-party code, new runtime, build or packaging dependency, license notice, Node requirement, helper responsibility, native binding or execution grant. The portable model remains host-free. Engine verification uses disposable paced silent output. No platform capability change.

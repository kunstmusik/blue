## Context

A supported shared path can remove a delay. Removing its entire Subchannel must also reconcile the incoming Send and routing controls. Compare `packages/blue-app/src/main/live-routing-workflow.integration.test.ts`, the shared playback evidence and the Mixer gesture matrix.

## Goals / Non-Goals

Admit removal of the single saved Subchannel containing its original enabled Pre delay. Retarget the surviving manual Post Send to Master and restore the authored graph through Undo.

## Dependency and checkpoint

Resume after Phases 303a–303d. Express removal and restoration as a change to the common processor and strip owner graph. Do not add a special route for one delay. Preserve the original behavior scenarios while rebasing. Earlier unpublished experiments have no runtime verification and do not constitute support.

The reusable checks compare the entire before and after graph, identify stale writes by strip incarnation and confirm that a live processor remains reserved through its fade. Capture a held source, compare each output through the topology correction, then exercise Undo, Redo, control changes and replay. Reject old meter values on a recreated strip while preserving the Master and surviving lanes. An older draining owner and a newly installed owner fading in require distinct checks.

## Decisions

Remove the strip and processor atomically. Verify routing correction, no continued processing on the deleted strip, held stereo samples, fresh strip and delay lifetimes, stale controls, meters, previews, history, save and reopen.

## Risks / Trade-offs

Reject direct instrument writes, protected automation, ambiguous references, unsafe transitions during a fade and unrelated changes. Multiple incoming edges require separate qualification.

## UI scope

No visible change. Reuse the existing controls. Report typed actions, simulated input and measured PCM separately.

## Constitution and license review

Original Rust in the existing GPL-3.0-or-later scope. No new dependency, copied asset, XML shape, runtime Node use or grant. Preserve typed history and host-owned playback. Keep script and hardware execution opt-in.

## Context

A Subchannel can receive both the main output of a channel and independent Sends, and can feed another Subchannel. Losing a disabled or outgoing Send may be inaudible until Undo or re-enable. Compare `packages/blue-app/src/main/live-routing-parity.integration.test.ts`, the shared playback evidence and the Mixer gesture matrix.

## Goals / Non-Goals

Exercise the running Score path on separate main output, incoming Pre and Post, disabled Send and outgoing Send cases, including the combination. Retarget only surviving inputs to Master, remove the deleted strip’s own Sends and retain their identities for Undo.

## Dependency and checkpoint

Resume after Phases 303a–303f. Express removal and restoration as a change to the common processor and strip owner graph. Do not add a special route for one delay. Preserve the original behavior scenarios while rebasing. Earlier unpublished experiments have no runtime verification and do not constitute support.

The reusable checks compare the entire before and after graph, identify stale writes by strip incarnation and confirm that a live processor remains reserved through its fade. Capture a held source, compare each output through the topology correction, then exercise Undo, Redo, control changes and replay. Reject old meter values on a recreated strip while preserving the Master and surviving lanes. An older draining owner and a newly installed owner fading in require distinct checks.

## Admission after reopening

An initial silent capture passed the live addition but failed to prepare the reopened ordinary project with outgoing Pre and Post Sends. The original fixed and dynamic startup paths require the fixed tap layout. Capture the ordinary ordered spans for processor-free projects with one manual outgoing Pre Send per Subchannel under the existing source limits. Match the desktop negotiation and the host test. Keep the fixed path, automation limits and shared profiles intact. An explicit capability refusal leaves ordinary playback available.

On desktop prefer the ordered graph for eligible independent Subchannels with main outputs to Master. Keep the previous profile for cascaded main outputs. Seven existing preview, queue and recovery tests caught an earlier overly broad change. Preserve acknowledgement boundaries even for a saved manual Send without an active automation writer. A failed Send edit can otherwise hitch a ride on its sibling’s queued graph. For ordered Score, defer the conflicting graph as a whole. Show the restore instruction and allow explicit correction after Undo returns to the acknowledged mix. Compare enabled state independently of Solo and physical chain sites independently of order within the tap. Redirecting an input when its destination disappears or returns belongs to the strip change.

## Decisions

Compare typed history, exact gate and target state, source and Send identity, revision, dirty state, save/reload and repeated Undo/Redo. Compare actual frame-aligned output and a fresh pass. Verify feedback rejection and no unauthorized stale write.

## Risks / Trade-offs

Keep the single saved delay profile independent. Stateful processors and additional shared profiles need their own checks. No visibility changes, hardware or permission expansion.

## UI scope

No visible change. Reuse the existing controls. Report typed actions, simulated input and measured PCM separately.

## Constitution and license review

Original Rust in the existing GPL-3.0-or-later scope. No new dependency, copied asset, XML shape, runtime Node use or grant. Preserve typed history and host-owned playback. Keep script and hardware execution opt-in.

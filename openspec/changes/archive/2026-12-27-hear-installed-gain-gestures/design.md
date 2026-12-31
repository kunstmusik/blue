## Context

The desktop already supports previewing compiled parameters and selected controls on dynamically routed strips. A newly installed gain uses a numeric port issued by the host for the confirmed processor only. On engines without ordered preview support the effect still accepts committed values.

## Goals and limits

Hear the qualified Master Post knob on ordinary Score playback while dragging, cancel to the confirmed scalar, commit one project edit on release and hear Undo. Preserve disjoint controls and Master-last routing. Multiple bindings, automation, shared playback and new gesture types are separate work.

## Decisions

Match the current document, revision, pass, enabled owner, full gain binding and value. Only the matching adopted scalar can displace the transient value without an explicit restore. Restore before an unrelated adoption, bypass or removal. Restore after a definitive refusal if the owner remains current. Stop on uncertain delivery or failed restoration. A stale cancellation must not commandeer a successor gesture. Reject unqualified writes before dispatch. Disable preview for this owner if proof cannot be established. Reverting the accessor and desktop selection together returns to committed-only behavior.

## Verification and risks

Cover the accessor, worker publication and cancellation, owner turnover, restoration and single-edit history. Verify an interface gesture on a controlled project with a real engine and silent capture. Separate typed setup, simulated input, native audio and physical devices. Check that ordinary compiled and routing previews retain their prior behavior.

## Electron UI reference

Review `packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx` and `packages/blue-app/src/main/live-mixer-reconciliation.ts` at 852c0bfe1. No new visible control, layout or focus policy. Use the existing effect interface, pointer capture and Escape. Verify the interaction and compare existing matched Mixer references, recording limits on visual evidence.

## Constitution and license review

Original Rust under existing component terms. No copied code, new dependencies, OS services, Node responsibilities, permissions, notices or packaging changes.

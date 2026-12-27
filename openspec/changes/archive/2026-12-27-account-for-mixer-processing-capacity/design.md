## Context

The four-processor limit rejects valid startup chains and conflates retained ownership with the finite reusable bank. The protocol reserves identifiers below 1024 for effects and 16 reusable positions for live additions. Compare `packages/blue-data/src/mixer/live-mixer-plan.ts`, the shared playback evidence and the Mixer gesture matrix.

## Goals / Non-Goals

Remove the four-effect restriction from qualifying processor lists. Use the logical and protocol limits for startup. Keep the physical bank, reservation, drain and compilation checks distinct for new installations.

## Decisions

Verify 5 and 48 processors including a direct versus indexed stereo comparison, bypass and reorder. Test simultaneous additions beyond physical capacity, existing owners, reservations, refusal and recovery, and the effect to Send token boundary. Preserve stable identities, ordered rows, Undo and fallback.

## Risks / Trade-offs

No unbounded allocation or compile work on the audio callback. Preserve the cold compiler budget and exact receipt protections. Large startup projects are independent of the maximum new additions in one run.

## UI scope

No visible change. Reuse the existing controls. Report typed actions, simulated input and measured PCM separately.

## Constitution and license review

Original Rust in the existing GPL-3.0-or-later scope. No new dependency, copied asset, XML shape, runtime Node use or grant. Preserve typed history and host-owned playback. Keep script and hardware execution opt-in.

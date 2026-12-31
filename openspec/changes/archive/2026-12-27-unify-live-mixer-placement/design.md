## Context

A startup-only rack and a separate empty-rack placement path cannot compose the gestures available in Electron. They also encourage a new branch for each effect shape. Compare `packages/blue-app/src/main/live-mixer-reconciliation.ts`, the shared playback evidence and the Mixer gesture matrix.

## Goals / Non-Goals

Represent qualified unbound stereo startup and runtime processors with a single ordered projection and one receipt-driven transition. Use stable owner keys, physical strip and tap, and order with respect to Sends. Reuse it for inserts, copies, bypass, moves, removal and Undo across eligible chains.

## Decisions

Materialize native rows from confirmed and proposed owners. Keep a retained processor and its control bindings independent of the site. Give copies and replacements distinct lifetimes. Preserve Master last, bypassed reservations and delayed retirement. Verify reorder across a Send, identity, failure recovery, automation isolation and held stereo audio.

Each committed edit, Undo or Redo identifies the Send actually switched off in the current document revision. When preparation or a prior delivery fails, the ordinary Score can close that one manual Send on the confirmed image. Compare the target, revision, slot and lifetime at receipt. Do not publish the pending insert or switch an automated owner. The first drag uses controls from the admitted session. Apply Solo changes against surviving source identities during partial arrangement removal and Undo.

## Risks / Trade-offs

Start with proven compatible unpanned stereo programs. Retain the established fallback and specialized writer protections for unsupported programs, and reject any unproven automation transfer. Rebase the pending Subchannel work on this design. Do not add a route or processor exception for a test fixture.

## UI scope

No visible change. Reuse the existing controls. Report typed actions, simulated input and measured PCM separately.

## Constitution and license review

Original Rust in the existing GPL-3.0-or-later scope. No new dependency, copied asset, XML shape, runtime Node use or grant. Preserve typed history and host-owned playback. Keep script and hardware execution opt-in.

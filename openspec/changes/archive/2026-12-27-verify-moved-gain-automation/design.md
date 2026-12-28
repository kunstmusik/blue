## Context

Electron packages/blue-app/src/main/live-mixer-playback.integration.test.ts exercises automation during playback. The Rust gain_handoff and warm_transfers tests separately cover a one-point assignment and moving a compiled owner. Neither proves a multipoint curve on that moved owner.

## Goals and limits

Use a held stereo input during ordinary Score playback. Retain one compiled writer across a placement change, curve assignment, edit and handback. Test a genuine nonconstant curve at the current beat. Keep installing an automated effect during playback, shared launches and parked sessions separate.

## Decisions

Use the real Player with a temporary null capture and typed ProjectHistory edits. Bound all waits and report receipt and frame evidence separately. Distinguish a curve at the current playhead from a restarted curve. Compare both channels at separated samples, check stale previews and restore manual ownership on Undo. Preserve existing protections on refused delivery and stale playback. A demonstrated unsupported path must retain the confirmed sound and remain open.

## Verification and risks

Keep device use opt-in. Check control and history ownership, undo-to-clean, timing and held-note continuity. Compare the new capture with existing single-point and ordinary queue tests. Do not infer precise first-block timing from settled windows.

## UI scope

No visible change. This verifies typed project actions through desktop playback. Pointer, hardware and other playback profiles are separate.

## Constitution and license review

Original Rust in the existing desktop scope, using Blue-authored fixtures. No new dependency, licensing obligation, native platform interface, Node boundary, packaging or script authority.

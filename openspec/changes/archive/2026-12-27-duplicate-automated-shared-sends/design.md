## Context

The Electron test in `packages/blue-app/src/main/live-routing-controls.integration.test.ts` duplicates a saved Send at 0.75 whose automation supplies 0.5, then edits the copy to 0.25. In Rust a shared project can acquire the same active curve during playback.

## Goals / Non-Goals

Exercise that gesture while the original is running, using the confirmed route and a distinct manual control. A saved curve before playback also needs engine startup publication and its own timing proof. Do not enable it in this change.

## Decisions

Use ProjectHistory to keep both Send identities distinct. Verify the old and new parameter, amount, automation and output separately. Check a later change to the original and a manual change to the copy, use Undo and Redo, and check the shared session and held voices. Distinguish action dispatch from direct typed commands. Keep the normal refusal while another change is in flight. Limit implementation fixes to demonstrated failures.

## Risks / Trade-offs

A constant amount can conceal a frozen curve. Compare a second automation value and use a held reference signal. Reject stale replies across history and stop. Treat re-creating a removed Send separately from changing its amount.

## UI scope

No visible change. Existing Mixer commands, labels, menu placement, focus, geometry and typography stay in place. This comparison concerns the sounding result and history.

## Constitution and license review

Original Rust and tests in Blue’s GPL-3.0-or-later scope. Electron supplies a behavioral reference only. No new dependency for development, packaging or runtime, no additional Node use, platform API, asset or license notice. Changes use typed history, preserve owner identity and retain the existing engine boundary. Use silent engine fixtures and report hardware separately.

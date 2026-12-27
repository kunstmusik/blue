## Context

Electron’s `packages/blue-app/src/main/live-routing-controls.integration.test.ts` establishes a saved automated Send before changing an independent copy. The native engine now has startup Send automation endpoints and confirmed shared assignments can already use them after startup.

## Goals / Non-Goals

Support one unambiguous saved source Send curve in the eligible shared layout, with later Score participation. First prove a real attributed Score and a Clip on the shared clock. Keep ordinary Score-first behavior intact and avoid expanding scripts, processors, private voices or automation scope.

## Decisions

Use a distinct sealed preparation for the automated launcher. Qualify the original project, preserve its keys and revision, compile the manual routing substrate privately and validate the saved curve against the exact original attachment and initial owners. Keep generic startup and comparison paths conservative. Do not permit a generic manual fallback to consume the prepared launch.

The host owns initial installation. Require the negotiated engine capability and verify exact receipt ownership before installing the projected project-beat curve on a parked session. Make it available for launch only after success. A rejected, cancelled or ambiguous installation retires the session and cannot start a voice. Preserve ordinary playback when supported. The desktop must seed the same receipt into the shared controls and reject competing manual writes. Stop and replay use fresh receipts.

## Risks / Trade-offs

A cloned project can lose owners or expose an unautomated public startup. Check for mismatched projects, stale plans, unsupported curves, altered payloads, missing capabilities and missing routing. Compare actual silent PCM at the first notes, subsequent breakpoints and after a Score join. Test edits and release separately. Keep unsupported combinations explicit.

## UI scope

No visible change. The existing launch command, clock, transport controls and Mixer indications remain. Verify behavior through a controlled desktop and native capture without opening audio hardware.

## Constitution and license review

Original Rust and tests in Blue’s GPL-3.0-or-later scope. Electron supplies a behavioral reference only. No new dependency for development, packaging or runtime, no additional Node use, platform API, asset or license notice. Changes use typed history, preserve owner identity and retain the existing engine boundary. Use silent engine fixtures and report hardware separately.

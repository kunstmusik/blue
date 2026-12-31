## Context

The live routing comparison follows `packages/blue-app/src/main/live-routing-controls.integration.test.ts` and the existing dynamic Send tests. A saved manual Send already has a compiled token. A new engine can now provide a routing port for it.

## Goals / Non-Goals

Allow the same supported assignment gesture on a shared manual startup Send. Do not transfer automation from an ordinary compiled writer or enable startup with preassigned automation in this phase.

## Decisions

Require an unambiguous dynamic binding on the shared layout. Check token, incarnation, slot, parameter and attachment before assignment or reuse. The host must negotiate the endpoint and existing handoff guarantees, confirm the project clock and preserve existing failure behavior. Guard pending manual writes, reassignment, stale proposals, history and release. Reject ordinary startup controls and unsupported panners. Continue to put the Mixer last.

## Risks / Trade-offs

Prepared manual controls and pending curve work can compete. Exercise the actual held audio and separate rejection of old capabilities, changed owners and delayed work. Keep manual fallback at its stored value and do not transfer its curve to an independent copy.

## UI scope

No visible change. Existing controls and queue feedback retain their design. Verify the resulting sound and the project model.

## Constitution and license review

Original Rust and tests in Blue’s GPL-3.0-or-later scope. Electron supplies a behavioral reference only. No new dependency for development, packaging or runtime, no additional Node use, platform API, asset or license notice. Changes use typed history, preserve owner identity and retain the existing engine boundary. Use silent engine fixtures and report hardware separately.

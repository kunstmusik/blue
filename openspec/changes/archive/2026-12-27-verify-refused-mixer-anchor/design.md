## Context

Electron's `packages/blue-app/src/main/live-mixer-playback.integration.test.ts` lines 2472–2479 and 2630–2764 distinguish an unavailable delay from a missing sample and test ordering around the failed insertion. Phase 305f6 exercises only local exclusion. Rust's `engine/unix/mixer/routing.rs` guards submitted cold placements using the last confirmed rack.

## Goals and limits

Ensure a whole document containing the refused descriptor cannot ride a later update. Leave explicit isolated independent delivery and repair to follow-up work. A scripted refusal cannot establish compiler behavior or sound.

## Decisions

Exercise failed and unsupported installation results over the existing private scripted connection. Use an eligible paste, same-chain dependency and disjoint chain. Compare actual command traffic, retained Send identity, Undo order and restoration. Keep the project as owner of authored changes and the session as owner of confirmed controls. Do not infer a cause from diagnostic text. Refusal preserves the confirmed graph. Ambiguous acknowledgement still retires the session. Stop and reap the private peer. Roll back by reverting the test-only change.

## Verification and risks

Count submitted commands so an identical final snapshot cannot hide a retry. Run the focused tests and routing suite serially, plus the portable checks. Separate live native verification from the scripted protocol contract and retain platform limits.

## Constitution and license review

Original Rust tests in the existing GPL-3.0-or-later scope. No new dependencies, helper duties, Node requirements, system services, permissions, resources or distribution changes. No desktop presentation changes.

## UI scope

No visible change. The test fixture exercises the Mixer below the desktop without altering controls, presentation or user-facing diagnostics.

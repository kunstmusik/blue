## Context

Shared playback and Score have different admission and lifetime checks. Their ordered processor rows must nevertheless describe the same physical taps and positions before a change to the owning Subchannel. Compare `packages/blue-app/src/main/live-mixer-reconciliation.ts`, the shared playback evidence and the Mixer gesture matrix.

## Goals / Non-Goals

Materialize eligible processors by identity, site, offset among Sends and actual token through one ordered row builder at admission, delivery and confirmation. Keep the existing saved-delay, bound gain and general unbound qualifications.

## Decisions

Test order on either side of a Send, parked and bypassed owners, absence, an Undo installation with a nonzero token, competing edits and rejection of forged or stale positions. Use the same builder when checking startup and recovered native status.

## Risks / Trade-offs

No expansion of eligible writers, permission grants, compiler budgets or strip deletion rules. Preserve held Clips, closure gates, startup memory, independent copies and Master last.

## UI scope

No visible change. Reuse the existing controls. Report typed actions, simulated input and measured PCM separately.

## Constitution and license review

Original Rust in the existing GPL-3.0-or-later scope. No new dependency, copied asset, XML shape, runtime Node use or grant. Preserve typed history and host-owned playback. Keep script and hardware execution opt-in.

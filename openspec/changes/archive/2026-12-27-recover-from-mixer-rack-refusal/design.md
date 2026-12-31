## Context

The native capacity case needs a corresponding test for desktop editing when the engine declines an installation. Compare `packages/blue-app/src/main/live-routing-parity.integration.test.ts`, the shared playback evidence and the Mixer gesture matrix.

## Goals / Non-Goals

Exercise controlled capacity refusal at the delivery boundary, keeping the confirmed rack and authored edit distinct.

## Decisions

Reject implicit retries through stale replies, unrelated edits and switches. Restore the confirmed presence through project history before a deliberate retry. Check healthy controls and stop and replay.

## Risks / Trade-offs

Controlled refusal is separate from actually filling all native slots. The supported profile remains bounded.

## UI scope

No visible change. Reuse the existing controls. Report typed actions, simulated input and measured PCM separately.

## Constitution and license review

Original Rust in the existing GPL-3.0-or-later scope. No new dependency, copied asset, XML shape, runtime Node use or grant. Preserve typed history and host-owned playback. Keep script and hardware execution opt-in.

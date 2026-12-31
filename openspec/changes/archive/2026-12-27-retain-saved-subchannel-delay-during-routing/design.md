## Context

The engine can keep a running processor while a Send changes destination. The original Master-only startup checks reject a delay saved on a Subchannel. Compare Electron’s `packages/blue-app/src/main/live-routing-parity.integration.test.ts` and the existing manual Send and retained delay cases.

## Goals / Non-Goals

Host startup and delivery for the prepared shared Subchannel delay. Reuse the existing protocol. Keep UI admission and unsupported effects separate.

## Decisions

Use the sealed placement and check the graph on both sides of the engine boundary. Keep the original token alive when the input changes. Compare actual stereo output around the acknowledged route change and on a fresh pass.

## Risks / Trade-offs

Master assumptions in startup and receipt comparison could silently bind the wrong site. Reject mismatched positions, missing writers, stale sessions or unverified ownership. A failure after publication must not be blindly retried.

## UI scope

No visible change. Use existing controls. Distinguish typed setup, silent output and real gestures.

## Constitution and license review

Original Rust work in the existing GPL-3.0-or-later scope. Electron supplies a behavior reference. Preserve typed history and the engine boundary. No change to XML, dependencies, notices, bundled assets, platform APIs or Node use. No new permissions or device access.

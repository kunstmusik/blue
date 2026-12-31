## Context

Adding a new Subchannel and a parallel Send should leave the saved Send and its delay sounding at the confirmed level. Compare Electron’s `packages/blue-app/src/main/live-routing-parity.integration.test.ts` and the existing manual Send and retained delay cases.

## Goals / Non-Goals

Bounded shared routing from a saved manual Subchannel delay. Preserve terminal Master, source ownership and the original delay. Defer automation and multiple concurrent processor replacements.

## Decisions

Follow the saved Send and new path case in `packages/blue-app/src/main/live-routing-workflow.integration.test.ts`. Distinguish logical channel order from physical ownership. Keep the original processor at its confirmed Pre slot and validate any new route using the existing dynamic allocation, receipt and gate checks.

## Risks / Trade-offs

Equal names or amounts cannot authorize a stale writer. Reject replacement or loss of a protected owner. Preserve its delay state throughout and exercise the new path both in isolation and while the original remains audible.

## UI scope

No visible change. Use existing controls. Distinguish typed setup, silent output and real gestures.

## Constitution and license review

Original Rust work in the existing GPL-3.0-or-later scope. Electron supplies a behavior reference. Preserve typed history and the engine boundary. No change to XML, dependencies, notices, bundled assets, platform APIs or Node use. No new permissions or device access.

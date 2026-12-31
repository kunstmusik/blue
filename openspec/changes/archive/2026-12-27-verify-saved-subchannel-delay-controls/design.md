## Context

Compare the saved Subchannel delay in Electron’s `packages/blue-app/src/main/live-routing-parity.integration.test.ts`. A delay running in the compiled Mixer can respond to existing control and bypass writers even when there is no live routing plan.

## Goals / Non-Goals

Isolate the compiled case and measure each channel separately. Keep development of new routing slots, effect movement and state transfer separate.

## Decisions

Use a deterministic stereo fixture with unequal delay times and gains, non-zero dry path and manual Post Send. Start Clips first and exercise a Score join without replacing the engine. Check output against independent dry and delayed sample expectations. Use the current project history for durable edits. Keep previews transient. Preserve Mixer-last ordering.

## Risks / Trade-offs

An attack check based solely on the dry stereo ratio may fail during a legitimate wet tail. Keep reference windows away from deliberate transitions. Assert the actual running owner and absence of a new attack where the reference can distinguish it. Verify unsupported requests do not falsely claim live coverage.

## UI scope

No visible change. Use the existing controls and distinguish typed setup and silent sample capture from pointer and physical device verification.

## Constitution and license review

Original Rust and tests under GPL-3.0-or-later. Reference Electron behavior only. No new dependency, Node role, platform API, bundled asset, project format, external source or notice change. Retain existing permission, cancellation, history and engine boundaries.

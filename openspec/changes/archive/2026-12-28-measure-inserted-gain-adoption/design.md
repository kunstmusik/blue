## Context

Electron packages/blue-app/src/main/engine-bridge.ts stages an automation definition before publishing the Mixer revision. CsoundEngine resolves the adopted bank before processing automation each block. The ordinary Score path uses elapsed seconds, unlike the existing project-beat fixture.

## Goals and limits

Check actual double-precision stereo samples in a null-output stock Score. Exercise the prepared gain after elapsed time, an intentionally distinct initial value, continuous curve, and cancellation without changing the audible graph. Keep ordinary device use, shared clocks and end-to-end Rust publication separate.

## Decisions

Use the native cold bank fixture and deterministic sample expectations from the acknowledged frame. Account for actual bank fade semantics rather than masking the first block with a long settling interval. Keep all test audio in memory. Use bounded waits, inspect the graph receipt and check the independent lane. Do not assume a successful automation store reply means a new definition has become audible. Retain the shipping refusal while testing the contract. Revert test-only edits if the fixture cannot isolate the behavior.

## Verification and risks

Exercise cancellation, rejection of competing manual writes and an ordinary adoption using a seeded linear definition. Check what is measurable under the normal manager. Keep retirement pressure, ambiguous delivery, cleanup on slot reuse and compiler limits separately visible until tested.

## UI scope

No visible change. This is a native mechanism test, with desktop gesture integration intentionally out of scope.

## Constitution and license review

Original MIT integration tests in the native engine using the existing Blue fixture and its existing dynamically loaded Csound runtime. No new dependencies, notices, packaging, permissions or Node boundaries.

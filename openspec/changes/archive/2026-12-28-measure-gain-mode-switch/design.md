## Context

Electron packages/blue-app/src/main/live-mixer-playback.integration.test.ts covers release and automation recovery. The Rust gain reads a private elapsed-time lane directly. The engine supports two separately named numeric ports and atomic automation batches. This test checks their joint behaviour on stock Csound.

## Decisions

Keep the original processor and both definitions. Deliver mode and value in one batch. In automation mode, follow the current Score clock and remember the last audible gain. In manual mode, interpolate to the authored value over 10 ms. Restoring automation takes effect on one common control boundary for both channels. Reject a batch with a missing definition without changing either channel.

## Verification and risks

Use a private engine with null output and an existing test signal. Bracket changes, verify complete stereo samples and guard against a new processor or pass. Distinguish validation, acknowledgement and observed adoption. Test failed publication before enabling any user interaction. If a paired change is unsafe, document that result and keep manual release deferred. This experiment cannot establish host cleanup, desktop history, realtime deadlines or device support.

## UI scope

No visible change. Native measurement only.

## Constitution and license review

Original native test code using existing Blue test facilities in the native MIT scope. No Rust or Electron code copied into the native component. No new dependencies, permission, Node service or distribution changes.

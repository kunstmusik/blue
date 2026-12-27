## Context

A delay that was already running at startup should retain its history when moved between supported points in the running Mixer. Compare Electron’s `packages/blue-app/src/main/live-routing-parity.integration.test.ts` and the existing manual Send and retained delay cases.

## Goals / Non-Goals

The single saved stereo delay, one original Subchannel and manual Send in supported shared playback. Additional processors, automated moves and arbitrary DSP remain separate.

## Decisions

Use the active strip identities, exact processor and authority from the routing receipt. Keep a single token at all times and process Master last. Verify the native placement at the change boundary. Use the same project command and history as stopped playback.

## Risks / Trade-offs

Changing a gate or destination at the same time could operate on the wrong path. Reject ambiguous changes, stale handles and transplanted identities. Confirm the refusal path with a different unsupported move. Distinguish moving a processor from stopping and compiling it anew.

## UI scope

No visible change. Use existing controls. Distinguish typed setup, silent output and real gestures.

## Constitution and license review

Original Rust work in the existing GPL-3.0-or-later scope. Electron supplies a behavior reference. Preserve typed history and the engine boundary. No change to XML, dependencies, notices, bundled assets, platform APIs or Node use. No new permissions or device access.

## Context

Separate tests cover the Send editor and the shared engine. A key or pointer gesture must still reach the saved path through the real desktop and project history. Electron follows the live binding and its control owner in `packages/blue-app/src/main/live-routing-reconciliation.ts` and `engine-bridge.ts`. Compare `score-automation-runtime-sync.ts` and the shared session in `native/blue-engine/src/engine/RuntimeScoreSession.cpp`. Rust uses the existing route receipt and Score clock. Keep the Mixer after all audio producers.

## Goals / Non-Goals

Exercise a saved Send from the workbench using real control events and a captured stereo performance. Verify cancelled gestures, one history action on commit, Undo and Redo while the same Score or Clip continues. Leave automated startup, simultaneous curve and topology replacement, reassigning an active Send and new panner coordinates for independent qualification.

## Decisions

Reuse the saved XML fixture and existing Score-first or Clip-first helpers. Drive the actual Send editor using simulated GPUI keyboard or pointer events, including Escape and the project undo path. Compare the gesture with Electron’s `packages/blue-app/src/renderer/components/workbench/panels/mixer/MixerSendDialogs.tsx` and the saved owner in `packages/blue-app/src/main/live-routing-workflow.integration.test.ts`. Keep PCM capture silent. Identify any programmatic panel setup, simulated input and unavailable devices explicitly.

## Risks / Trade-offs

A typed project command alone can bypass focus, preview, release or history handling. Preserve the prior sound on refusal. Revert this opt-in path independently if a held source cannot be preserved.

## UI scope

No visible change. Keep the existing gesture, typography, history and keyboard paths. Test the runtime effects of this change separately from pointer and physical audio checks.

## Constitution and license review

Original Rust implementation and fixtures in the existing GPL-3.0-or-later scope. Electron is a behavioral reference. No new runtime, build or packaging dependencies, Node integration, platform services, assets, third-party code or notices.

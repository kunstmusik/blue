## Context

Electron packages/blue-app/src/main/live-mixer-playback.integration.test.ts around line 2871 compares a file selector's value in the processor. Existing native tests observe the byte length. Two different names of the same length distinguish actual content changes from length changes.

## Decisions

Use the existing stock engine test and isolated Csound instance with no audio device. Use a constant source and explicit expected channel samples. Stage a string and gain for a retained owner with a single document, request, generation and base revision. Check stale and cancelled work separately. Verify the resulting value and receipt together. File names are inert labels in this test.

## Risks and verification

A write escaping before publication could expose a mix of old and new values. Include negative controls for the audible state before adoption, cancelled work and stale requests. This comparison exercises the native boundary directly. It does not prove the Rust wire encoding, desktop gestures, physical playback or sample access. Withdraw the new case if it depends on an unsupported engine implementation and retain the measured limitation.

## UI scope

No visible change. No changes to desktop actions, dialogs or control styling.

## Constitution and license review

Original C++ tests in the existing native engine scope. No copied code or dependencies. No runtime, platform service, packaging, host authorization or Node changes.

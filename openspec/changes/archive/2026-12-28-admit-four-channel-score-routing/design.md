## Context

Electron packages/blue-app/src/main/live-mixer-playback.integration.test.ts includes the four-channel whole-CSD Score. Phase 310c measures four distinct lanes in an ordinary Rust host. A desktop request needs a correct fallback and meter mapping.

## Decisions

Use existing Mixer selection and capability negotiation. Restrict admission to the verified ordinary dry profile. The desktop must not select stereo as a replacement. Preserve scheduled and shared profiles, undoable Mixer gestures, gate and meter order, and the previous sounding graph on rejection. Avoid exposing any wider live processor claims until the whole ordered path is qualified.

## Risks and verification

Use a silent controlled engine through the desktop and independent output signals. Exercise an eligible routing change, Undo, Redo, refusal of an unsupported processor, stock fallback and meter width. Track unverified physical output separately. Revert the new selection if fallback reliability or lane preservation is not established.

## UI scope

No visible change. Reuse the existing Mixer controls and notice mechanism.

## Constitution and license review

Original code, existing terms and synthetic test input. No added dependency, platform service or asset.

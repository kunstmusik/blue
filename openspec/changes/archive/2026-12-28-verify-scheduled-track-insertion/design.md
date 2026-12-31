## Context

Electron packages/blue-app/src/main/live-mixer-playback.integration.test.ts covers a mono Track using whole-CSD playback. Rust additionally uses a scheduled media reader for eligible dry Tracks. Both the writer and intended pan image require explicit verification.

## Decisions

Check the selected writer after successful engine admission. Keep authorization and reader selection intact. A running reader without the required processor handoff must preserve previous sound and disclose the pending change. Reuse the normal Mixer, history and transport commands.

## Risks and verification

Exercise a panned mono test signal on a no-device run. Check both stereo outputs before and after the edit, Undo and replay. Distinguish deferred insertion from live application and shared Score from Clips. Do not derive a wider capability from this observation.

## UI scope

No visible change. Reuse the existing Mixer controls and notice mechanism.

## Constitution and license review

Original code, existing terms and synthetic test input. No added dependency, platform service or asset.

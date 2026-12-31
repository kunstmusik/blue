## Context

Electron separates scheduled ranges and replacement of a completed stock performer in packages/blue-app/src/main/shared-project-playback.ts. The Rust shared launcher can apply an initial saved loop. Ordinary Score repeats start a new engine pass and need separate admission and restoration.

## Decisions

Begin with a powered shared launcher and a real prepared range. Use the existing unequal stereo Clip with a Score participant, distinguish the gain on opposite sides of a wrap and retain the original voice. Prove at least two wraps. Exercise Undo and Redo on the running session. Do not widen the supported graph or enable new writes.

## Risks and verification

A false pass can result from a range never applied, a muted Score or a Clip repeating at the same instant as the Score. Assert transport and range evidence separately from measured samples. Keep valid cancellation and stale-owner behavior. Any mismatch requires diagnosis before recording support. Roll back a localized correction independently of the earlier admission work if needed.

## UI scope

No visible change. The test exercises the engine API below the existing launcher.

## Constitution and license review

Original Rust within the existing component scope and controlled local fixtures. No new assets, dependencies, authorization or device use.

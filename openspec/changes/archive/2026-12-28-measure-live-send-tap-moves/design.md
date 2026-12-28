## Context

Electron packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx distinguishes Pre and Post. Compare the desktop command with generated processing order, using a source whose level makes those two locations sound different.

## Decisions

Use the existing opt-in silent engine harness. Select the Send in GPUI, move it through the chooser, then Undo and Redo on one pass. Include both stereo lanes and explicit evidence for settled states. Keep a transcription of the signal calculation with the test.

## Risks and verification

A restarted source, silent gap or duplicate path could produce an apparently valid final level. Check the continuity of the captured span, history and playback ownership. Do not infer hardware timing from a paced file capture.

## UI scope

No visible change. Reuse the existing Mixer controls and notice mechanism.

## Constitution and license review

Original code, existing terms and synthetic test input. No added dependency, platform service or asset.

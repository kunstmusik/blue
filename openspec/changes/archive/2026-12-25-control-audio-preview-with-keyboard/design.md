## Context

Phase 188. Keyboard access to an audio file should not require using project playback or a pointer.

## Decisions

Reveal Audio File Player through the stable panel command, including floating ownership. Only accept preview keys at waveform focus. Reuse the existing playback owner, stop, play, pause and seek actions with cancellation and token checks.

## Electron UI reference

At ecbd0b403 the Electron baseline used packages/blue-app/src/renderer/styles/index.css and a fresh dark capture of Welcome and the 26 panel routes on macOS at 1200 × 768 logical pixels (100%) and 900 × 650 (120%), Retina scale 2. The project was a disposable copy of rust/fixtures/sine.blue with muted audio. Compare matched GPUI offscreen views and distinguish platform rendering from geometry. Electron AudioPlayerPanel.tsx and AudioPlayerWaveform.tsx provide visible buttons and waveform seeking. Additional Rust shortcuts are local to preview focus.

## Constitution and license review

Original Blue work under the existing project terms. No third-party source or assets incorporated. No new runtime, build or packaging dependencies, Node requirement, helper expansion or native service. Preserve the release default, project XML, history and execution permissions. Use Electron for visual comparison and keep authored content independent of application styles.

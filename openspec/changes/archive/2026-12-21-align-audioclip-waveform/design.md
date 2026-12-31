## Electron UI reference

Compare `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/AudioClipWaveformEditor.tsx` and `packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/AudioClipScoreObjectEditor.tsx` at `1b733fb30`. Use the scheduled Track excerpt with the same five-second stereo source and the same authored duration. Also compare the legacy version without stored duration. Record matched dark-mode macOS screenshots at 100% and a constrained viewport. The waveform header, marks, channels and selected range are the focused comparison.

## Design

Keep the first view separate from the WAV extent. Prefer a positive authored duration for the nominal view and use an explicit excerpt end when duration is unavailable. Keep the loaded file reachable through zooming out. Keep the native file duration visible. The ruler depends on available width and the visible range. Keep existing project-scoped drag, playback and editing ownership.

Use source-wide min/max bins from the same bounded WAV observation. Read short recordings contiguously at higher density within the existing byte budget. Keep a bounded sampled overview for bigger files. Aggregate the visible waveform against draw columns, preserving extrema. Do not use interpolated geometry as a source of samples or edits.

## Constitution and license review

Original code follows behavior from the repository's GPL desktop reference. Existing license scopes and dependencies apply. No runtime, build, packaging or Node dependencies change. The established authorized and cancellable native WAV reader remains the host boundary.

## Context

Authors need to inspect local instruments, navigate directories and preview recordings without changing project content.

## Goals / Non-Goals

Provide a lazy File Manager with native roots, favorites, folder navigation and dispatch to the matching tool. Inspect SF2 instruments and presets in SoundFont Viewer, with copy and file selection. Provide an independent Audio File Player with local waveform, metadata, seek, pause and looping. Diagnose unsupported decoders. Check cancellation, malformed input, stale work, floating and project isolation. Preserve unrelated workflows and execution boundaries.

## Electron UI reference

Compared `packages/blue-app/src/renderer/components/workbench/panels/audio-player/AudioPlayerPanel.tsx`, `tools/FileManagerPanel.tsx` and `tools/SoundFontViewerPanel.tsx`. File Manager spans the bottom with refresh above a tree. The right dock contains the player’s Open, waveform, transport with Play and loop icons, time and metadata, or the SoundFont picker above instrument and preset lists. The captures show empty file views and collapsed roots. Compared captures of the dark macOS renderer at 2× using advanced.blue with two adjacent phrases at 1200 × 768 (100%) and 900 × 650 (120%). The Electron reference is the maintained source at 1f4bd3d7a.

## Decisions

Keep file access in hosts and perform bounded inspection off the UI thread. Use a separate lifecycle for file preview with the existing engine. Never start project playback, execute file contents as project code, or grant a project media access through preview. Limit formats to tested native decoding and document the Chromium difference.

## Risks / Trade-offs

Guard commands by document and frame. Check dismissal, stale selections and saved state when changing layouts.

## Constitution and license review

Original code in existing license scopes. No new runtime, build or packaging dependencies, Node launches, helper services or assets. Existing notices apply.

## Context

The desktop shell combined the earlier prototype controls with the project transport. A single left-aligned readout, generic component variants and responsive editor buttons made the time position and colors depend on unrelated state. Use the Electron app at `bd6766138` as the primary reference, including `MainToolbar.tsx`, `PlaybackControls.tsx`, `ToolbarDisplays.tsx`, `ToolbarBlueLive.tsx`, `toolbar-formatters.ts` in `packages/blue-app/src/renderer/components/menu-bar/`, the renderer stylesheet and a running reference. Match the time bar to `ColumnHeader.tsx`, `ScoreOverlayLines.tsx` and `MarkersBar.tsx` in the Electron score panel.

## Goals / Non-Goals

Match the transport's composition, responsive layout, typography, values, icons and states. Preserve access to displaced commands. Shared audio, Blue Live, unrelated editor panels and new playback modes remain separate work.

## Decisions

- Reserve equal left and right tracks around a fixed pair of cards. Use the renderer's effective width breakpoints and rem-based dimensions. Share the header height calculation with dock reflow. Keep the Playhead values, controls and space to edit when a highly magnified window cannot fit both cards. Hide the source status strip at the smallest heights.
- Use the current project ruler settings and tempo map. Format the elapsed playhead, range endpoints and duration at the view boundary. Keep full coordinates available when labels truncate. Use project tempo for the range and clock anchor, including when the engine uses an authored Global Score tempo. The live beat follows Csound. The timeline owns the preview, and cancellation discards it without a history entry or playback change.
- The workbench owns commands and menu routing. Keep the native macOS menu and an in-window menu on platforms without one. Preserve pending-edit, history and playback checks. Keep the existing player the sole owner of run, stop and cleanup. An unavailable engine capability cannot start another action. Keep playback cues available in a Playback menu. Only the active workbench updates the native menu checkmarks. Change those items in place because the GPUI 0.3.0 macOS implementation retains actions from every menu installation. Reveal the existing Output panel on a player failure without reopening it on later edits.

## Risks / Trade-offs

A fixed viewport breakpoint without zoom normalization can overlap the docks. Test the rendered bounds at the thresholds and zoom extremes. Check idle and selected ranges in both desktop apps at equal width, scale and zoom. Record intentional differences in the capability evidence.

## Constitution and license review

Original Rust work in the existing GPL-3.0-or-later application and model scopes. Use Blue's own Electron behavior and theme as the reference and existing GPUI Kit Lucide assets (ISC and Feather MIT notices). The macOS host directly references GPUI's already locked [objc2-app-kit and objc2-foundation 0.3.2](https://github.com/madsmtm/objc2/tree/7b1abfd750a2cacaea71d6a56ecfb83cb7de560b/framework-crates) for native checkmarks. The [MIT terms](https://github.com/madsmtm/objc2/blob/7b1abfd750a2cacaea71d6a56ecfb83cb7de560b/LICENSE.md) permit use in this scope. Extend the existing bundled notice with both components and their revision. No additional packages, copied source, Apple SDK files, XML changes or execution permissions.

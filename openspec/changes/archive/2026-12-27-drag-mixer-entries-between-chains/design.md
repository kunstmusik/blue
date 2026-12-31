## Context

[Chain rendering](../../../apps/blue-gpui/src/workbench/mixer/view.rs) currently resolves project effects through [library drag](../../../apps/blue-gpui/src/workbench/mixer/clipboard.rs). The clipboard regression test expects a fresh key when dragging from a project strip to another strip. Replace that expectation for internal moves only. [Move Send](../../../apps/blue-gpui/src/workbench/mixer/send.rs) already provides a scoped destination dialog, rejection reasons and cancellation.

## Electron UI reference

At 007e0ea3d, [ChannelStrip.tsx](../../../packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx) separates internal drag from library drop, validates the session, subtracts one when moving down the same list and focuses the destination. Alt+Arrow pushes a row and Alt+M opens Move Send. [Mixer styles](../../../packages/blue-app/src/renderer/styles/index.css) put a centered uppercase tap label above a 50-pixel scrollable list with compact rows, a warning-colored S, muted bypass, selection highlight and focus tint. Use the existing GPUI strip geometry and semantic colors, a visible insertion edge, Body for menu and choice text, Callout for rejection reasons and Title 2 for dialog titles. Keep disabled choices visible. Extend Alt+M and the menu to effects and exact positions for keyboard access to the drag destinations. No new icons.

At 007e0ea3d, packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx supplies the gesture reference. Isolated Electron captures on macOS at 1200 × 768, 100% and 900 × 650, 120%, both at 2× display scale, show the Master strip fixed right. Dragging the first Delay below Gain in the delay study moves the selected row with no visible line in the captured hover. In the Send study Alt+M opens a centered Move Send list with reasons below blocked targets. These captures used a synthetic drag over the React handlers and no playback. They do not establish what the engine adopted. GPUI adds an explicit insertion edge and gives effects the same keyboard access as Sends.

## Decisions

1. The source Mixer owns the row key, document, revision, frame and presentation. Capture those with the row and validate on threshold and release. Keep the internal identity distinct from transferable library XML. A rejected Mixer gesture can never fall through to copy. The existing drag interceptor consumes Escape before transport. Stop on activation loss and reject lost owners, obsolete frames or project changes.
2. Use the same row bounds to draw the insertion edge and choose the slot. Empty space targets the end. Suppress moves immediately before or after the source. Pass the slot before source removal to the portable operation, where normalization happens once. Resolve strips by stable ID. Keep the chooser's append shortcuts and routing reasons and expose intermediate positions without relying on names as identities.
3. Workbench validates pending drafts and submits the typed command through ProjectHistory. Follow only a committed move, revealing and focusing the destination by stable entry key. A rejection leaves pending edits recoverable. Keep the project and audio acknowledgement paths independent. No new claims about audible transitions or guaranteed live support.
4. Roll back by reverting this desktop gesture change independently of portable move support. No file migration is necessary.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later desktop scope under [Blue licensing](../../../LICENSING.md). Electron supplies behavioral and visual references only. Keep one document, typed operations, scoped revisions and host ownership. No new runtime, build or packaging dependencies, Node services, native bindings, assets, permission grants or notice changes. Use GPUI on macOS, Linux and Windows. Record platform gaps separately.

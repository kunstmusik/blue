# Phase 53 design

## Context

Effect authors need to find the correct pre or post effect in a project and test its bypass, order and removal without editing XML.

## Electron UI reference

Inspected the dark Electron build and sources at `75bf3afbd`, including `packages/blue-app/src/renderer/components/workbench/panels/MixerPanel.tsx`, `mixer/ChannelStrip.tsx`, `EffectsChainContextMenu.tsx` and `styles/index.css`. Mixer insert study has Orchestra 1, Bus and two Gain effects on Master. Captured the default bottom panel and full area at 1200×768 and 900×650 on macOS, 2× display, 100% and 120% zoom. The toolbar is 38 logical pixels high, each strip is 88 wide, lists are 87×50, the selected insert menu is 176 wide and Master stays at the right behind a two-pixel accent rule. Compare those states against the same project in GPUI.

## Decisions

Use the existing project editor, panel registry, Workbench and Player. Prepare projections on revision changes and share layout with hit testing through rem units. No simulated meters. Show authored levels, routing, extra render time and mute and solo indicators as read-only until the dedicated mixer phase. Leave unimplemented actions out of the menus. Double-click effect windows and definition editing follow in their own changes. Keep the normal bottom group and its existing fullscreen toggle.

## Risks and recovery

Reject stale identity and revision before publication. Discard transient state on cancellation. Replay the accepted change through the same history and invalidate playback. Verify save, reload and competing edits. Keep data intact if any step fails.

## Constitution and license review

Checked ownership, lifecycle and licensing before research and after design. Original GPL-3.0-or-later work with the existing Electron sources and MIT Blue data behavior as references. Keep existing attribution and distribution terms. No external code, dependency, asset or packaging changes.

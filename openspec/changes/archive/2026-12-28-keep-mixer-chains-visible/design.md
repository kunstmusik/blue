## Context

The usual desktop effect tests maximize the Mixer group. A visible selector in those tests does not establish reachability in the default bottom dock.

## Electron UI reference

Checked the Phase 305g macOS 2× matched Mixer captures of mixer-insert-study.blue with Gain on Master Pre, at 1440 × 900 and 100% and 900 × 650 and 120%. The reference files packages/blue-app/src/renderer/components/workbench/panels/MixerPanel.tsx and packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx at 21a91d830 are unchanged through 05297ef32. Both dark views show Enabled, Extra render time, plus and Add Subchannel, then a trailing settings gear. Strips show the name, M/S, Pre, pan when applicable, Level, Post and routing, with Master at the right. Post falls below both captured dock viewports. Rust retains explicit group headings, equal strip widths, native Kit pane controls and the existing scrollable layout. Preserve the composer's chosen split. Improve focus visibility where needed without squeezing hit targets.

Repeated the comparison with focused Pre and Post in the default dock at both sizes. Electron reached Pre by Tab from Solo and GPUI by click. Both navigated to Post by keyboard, keeping Master on the right. Retain the thinner Kit focus outline and the user's split. The focused chain should scroll into view with no change to panel sizing.

## Decisions

Keep one vertical strip viewport and the scrolling channel region alongside a fixed Master. Use the actual geometry at the current zoom. Distinguish a focused editor from row navigation. Do not move unrelated views, mutate project state or reset a deliberate scroll on repaint.

## Risks and verification

Check empty and overflowing chains, narrow and detached surfaces, Post activation and context menus, keyboard focus while editing text, stable identity on moves, removal and Undo. Use visible bounds and real input at normal and constrained sizes. Record any remaining native interaction gaps separately.

## Constitution and license review

Original work within the desktop license. No added dependencies, services, packaged assets or third-party code.

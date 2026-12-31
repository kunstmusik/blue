## Context

Phase 305g uses the portable paste-effect-before-mixer-entry change and existing GPUI Mixer chains. File imports, internal moves, normal clipboard paste and audio delivery retain their own contracts.

## Decisions

Use the upper and lower halves of the existing 24-unit row for before and after. Share scroll-adjusted bounds and the insertion line with internal moves. This keeps one scroll child per entry and leaves row height, pointer selection and double-click unchanged. The chain background only accepts a Library drop into empty space or an empty list. A focused chain can paste a Library effect before its selected row with Cmd/Ctrl+Shift+V. Ordinary Paste still follows selection. The right-click Paste Library Effect Before command shows the shortcut in Callout alongside the Body label and retains the exact clipboard identity. No competing desktop binding was found in source. Lift the effect drag chip like the move preview so the pointer and boundary remain visible.

Carry the captured row ID, side, channel and tap through transfer publication. Validate scope and source on release and again through draft settlement. Reject missing rows. Reveal and focus the inserted entry through the existing list owner. The drag owns the first hovered Mixer scope until release or cancellation. A stale scope cannot target replacement rows or empty space. A cancelled drag leaves no local pending state.

## Electron UI reference

Source baseline at 34c2ed541 in `packages/blue-app/src/renderer/components/workbench/panels/mixer/ChannelStrip.tsx` lines 833–864 and `packages/blue-app/src/renderer/components/libraries/LibraryDropMarker.tsx`. Electron places a focusable accent marker (h-2, active h-3) before each effect or Send, a drop-after row and a trailing append target. GPUI uses the same primary edge highlight and focused list navigation as internal movement to avoid adding tab stops and shrinking the visible chain. Keep existing Subheadline labels, disabled and selected styling, icons and theme. Matched screenshots compared on macOS with mixer-insert-study.blue and an effect dragged over Master Pre, dark theme, 1440×900 and constrained viewport, 2× display scale and 100% and increased zoom. Linux and Windows comparisons remain open.

## Risks / Trade-offs

An overlapping list and child must not both show insertion indicators or produce two copies. Verify scrolled geometry, differing selection, focus, adjacent internal moves and stale drops. Keep physical pointer and live audio evidence distinct from headless tests.

## Constitution and license review

Original GPL-3.0-or-later Rust work and tests within existing license scopes. Electron supplies behavior only. Preserve canonical XML, typed history and the existing live reconciliation contract. No new runtime, build or packaging dependencies, Node helpers, assets, native services or license notices.

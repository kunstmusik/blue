## Context

Both controls are clickable GPUI elements. Use the existing keyboard activation path on focused elements and the existing click handlers.

## Electron UI reference

At `9e26a0e7e`, `packages/blue-app/src/renderer/components/ColorPicker.tsx` renders twelve named buttons in two rows before sliders and hex. `packages/blue-app/src/renderer/components/workbench/panels/shared/line-editor/LineDefinitionTable.tsx` uses per-line color, name and range fields. Retain the desktop dark theme, authored colors, 20-unit presets, 27-unit rows, existing Body typography and icons. Add a semantic focus border to actionable choices. Matched captures of the focused controls remain unverified.

## Goals / Non-Goals

Provide focus and deliberate activation without changing draft, history or playback ownership. No new color or curve operations.

## Decisions

Use Tab and Shift+Tab in visual order, with Enter or Space to activate. Use color hex values and line numbers with names or Zak channels to distinguish choices. The active line remains a group of editable fields. Inactive choices retain the existing revision and draft checks. Traversal alone never selects a line or publishes a color.

## Risks / Trade-offs

Avoid putting text inputs inside button semantics. Check activation on key release, traversal without publication, and pointer behavior with the existing tests.

## Constitution and license review

Original GPL-3.0-or-later desktop code. No new runtime, build or packaging dependencies, Node helpers, assets or third-party material. No new model or platform behavior.

## Focus review

A bright border against a preset cannot guarantee contrast across all twelve colors. Paint a dark separator beyond the swatch and hover border, then a two-unit bright band against that separator and the popover. Track the line table's scroll offset with the current line editor. Reveal the focused row in its actual window when focus changes so manual scrolling can still move away.

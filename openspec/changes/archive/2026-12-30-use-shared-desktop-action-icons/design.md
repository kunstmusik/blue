## Context

Several commands use Unicode arrows, menu marks, plus signs or crosses as visual substitutes. Blue already registers Kit AllAssets.

## Electron UI reference

At `22e5c98dd`, `packages/blue-app/src/renderer/components/workbench/panels/ClipsPanel.tsx` uses a 14-unit Plus for Create Scene and Ellipsis for menus, 12-unit GripVertical for dragging, and small Play and Square indicators. Preserve the dark desktop theme, toolbar order, control bounds, hover and disabled colors. Use Body 13/16 for standard labels and existing Callout 12/15 in compact inspectors. No fresh matched captures were available before implementation.

## Goals / Non-Goals

Replace action glyphs while leaving authored text, arithmetic, keyboard shortcuts and meaningful punctuation alone.

## Decisions

Compose named Kit buttons with bundled icons sized in zoom-aware units. Put explicitly sized icons before labels as children because Kit resizes its dedicated button icon. Keep expanded state on the disclosure control. Preserve original selectors, state guards, roles, focus, keyboard handlers and existing press or release behavior. Retain current layout wrappers, including non-button drag handles. Distinguish an empty slot's stop-marker action from a currently playing clip's Stop command.

## Risks / Trade-offs

Check compact labels for clipping and accessibility names for decorative punctuation. Exercise pointer and keyboard commands at their existing owners.

## Constitution and license review

Original GPL-3.0-or-later desktop code using the previously reviewed GPUI Kit 1.2.0 Lucide assets already bundled by AllAssets. No new assets, runtime, build or packaging dependencies, Node helpers or distribution obligations. Existing notices apply.

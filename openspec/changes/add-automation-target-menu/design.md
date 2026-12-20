# Design

## Context

Phase 66 owns the project parameter catalog, stable owner and row targets, enablement, selection, and typed assignment operations. The GPUI header currently builds its controls in `apps/blue-gpui/src/workbench/timeline/layer_controls/header.rs`. Its existing layer identity is the anchor for presentation and command dispatch.

## Goals / Non-Goals

**Goals**

- Match the Score layer chooser and selected-line header, including native popup focus and dismissal.
- Report the outcome of project commands and show the result for the same row after undo, redo, and reload.

**Non-Goals**

- Curve drawing and editing belong to Phases 68–70. Active-run synchronization belongs to Phase 73.

## Electron UI reference

At `ac848de00`, the controls and menu wiring are in `packages/blue-app/src/renderer/components/workbench/panels/ScorePanel.tsx` and `packages/blue-app/src/renderer/components/workbench/panels/score/automation/AutomationTargetMenu.tsx`. Group construction comes from `packages/blue-app/src/shared/project-editor/snapshot-score-automation.ts`.

The planning capture used a disposable copy of `rust/fixtures/mixer-insert-study.blue` with Score docked at Root, dark Blue theme, macOS at 2×, content areas 1200 × 768 at 100% and 900 × 650 at 120%. In the `targets` and `master` states, the compact row has color, M, S, N and A controls in that order. The A control is a small outlined text button. It opens a dark menu below the row with a subdued group heading, white labels and right chevrons. The mixer choices are Channels, Sub-Channels and Master. Master opens a highlighted cascading submenu with Pre-Effects, Post-Effects and dB. In `small-targets`, Clear All appears after a divider once dB has been assigned. Source shows a second line for the swatch, parameter name and previous/next chevrons on rows at least 44 logical pixels tall when a selected parameter resolves. The separate `tall` state after a 116-pixel row-height drag shows the green dB swatch at left and previous/next chevrons at right. Refresh captures of compact and tall rows, open groups, ownership markers and docked and floating dismissal before implementation.

The chooser follows current Electron eligibility. SoundObject rows show enabled arrangement instruments and enabled mixer groups. Tracks show their own eligible instrument and linked source channel by Track identity. Effects and sends follow their chain and owner. The mixer catalog may retain Pan for other callers. The A chooser exposes the current Electron dB choice. BlueX7 semantic groups and location labels appear once the Phase 66 BlueX7 prerequisite is verified.

## Decisions

1. Keep group construction deterministic and derive it from Phase 66 metadata. Presentation labels never resolve a target. Include enough owner context for indistinguishable captions. Resolve the clicked row key, target handle and captured revision again before applying a command. Show an unavailable reference distinctly from a missing one where the catalog distinguishes them. Cleanup uses the Phase 66 validated set.
2. The header owns popup and focus state in the panel's current window. Opening another popup, navigation, target removal, panel migration or close dismisses it. Close a chosen command's menu promptly. Dispatch through project editor draft settlement and report rejection without optimistic row mutation. A delayed callback from the old window cannot reopen or retarget it.
3. As in `AutomationTargetMenu.tsx`, choose Assign with enablement for an unused inactive parameter, Assign without changing enablement for one on another row, and Remove for the current row. Reassignment takes the destination palette and preserves existing points. Assignment, line selection and color use the Phase 66 project history commands with semantic labels. Preview-free display changes refresh the affected controls only. Assignment that changes compiled inputs invalidates preparation before explicit replay. Color and selected-line edits follow current committed-edit invalidation. They never write parameter values to the engine. Report retained curves that prevent later Mixer deletion and allow reassignment.

4. Subscribe the header to relevant catalog changes and history replay. The `ScoreChanged` path in `apps/blue-gpui/src/project.rs` omits some arrangement and Mixer changes. Refresh on assignment enablement and names, Mixer enablement, and effect or send membership and order even when row geometry stays the same. Keep this dependency narrow. An open menu with obsolete targets closes, and reopening reads the current revision.
5. Keep the tall-row footer recoverable when its saved selection becomes missing or unavailable. Show the unresolved selection without an editable swatch. Previous and next cycle to a resolved line in the chosen direction, skipping unresolved references. The A menu still exposes available assignment and cleanup actions. Keep the saved selection until an explicit reversible choice or cleanup. This addresses the current Electron footer disappearing on unresolved selection.

## Risks / Trade-offs

Owner routes can change during a menu interaction. Freeze the displayed intent at open and let validation reject an outdated choice. Exercise two same-name effects, nested rows with repeated names, and Track unlinking while a popup is open.

## Constitution and license review

The document validates and writes authored fields. Timeline state is transient, and the host owns playback invalidation. Implement within the existing GPL-3.0-or-later GPUI scope. The Electron sources and captures are behavioral references. Draw labels and chevrons with existing UI primitives. No cross-scope material, new dependency, asset, inventory or bundle change is planned.

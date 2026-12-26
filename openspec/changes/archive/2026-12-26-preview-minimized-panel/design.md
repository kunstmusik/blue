## Context

At `9c370e854`, there are two paths in `apps/blue-gpui/src/workbench/`.

- `presentation.rs::minimize` parks existing panes with their origins. In `rail.rs`, the restore icon calls `restore_edge` and each named button calls `toggle_slideout`. The overlay guards outside mouse-down, including same-button toggles. The activation observer in `workbench.rs` cancels edge drags but does not dismiss previews. Losing all focus differs from focus moving to another control.
- `presentation.rs::toggle_edge` instead calls Kit’s `DockArea::toggle_dock`. Saved closed docks can return through `preferences.rs::apply_layout`. In pinned `gpui-component` 1.0.0, `src/dock/tab_panel.rs` lines 465–490 and 566–714 explicitly reopen a closed bottom dock on title or tab click. Testing Blue’s rail alone misses that path. Confirm the exposed controls after menu toggle, dock chrome collapse, resize and reload before implementation.

## Electron UI reference

At `9c370e854`, `packages/blue-app/src/renderer/components/workbench/WorkbenchShell.tsx` lines 416–420 and 630–717 separates rail selection from group restore. In that directory, `AuxiliaryRail.tsx` starts with restore then ordered tabs. `auxiliary-layout-model.ts::toggleMinimizedAuxiliaryPanel` toggles an edge’s open panel without docking it. `AuxiliarySlideout.tsx` shows the title, Dock and Hide actions above the selected content. `auxiliary-layout-dockview.ts::isAuxiliaryInteractionTarget` includes portals, menus, listboxes and dialogs. The Electron outside-press handler does not establish keyboard or window blur behavior. Extend dismissal to both per request and retain GPUI’s single preview per workbench. Electron’s center document group merge is unrelated.

The [Phase 38 captures](../../specs/desktop-workbench/evidence.md#phase-38-edge-docking) at `21c52466c` compared Output minimized, overlaid and pinned on all edges. The [capture design](../archive/2026-12-18-extend-workbench-docking/design.md) records 40 px sides, 36 px bottom and blue active edges. Before implementation inspect fresh running Electron and current GPUI views on macOS, dark theme, 2× display, disposable `examples/soundObjects/pianoRoll.blue`, 1200 × 768 at 100% and 900 × 650 at 120%. Match the same pair of tabs, edge, selection and state before, during and after preview. Record revisions, actual geometry and observed differences. Historical captures alone cannot verify this change.

## Goals / Non-Goals

A transient visit to one auxiliary panel should leave the Score usable at its existing size. Preserve explicit Window reveals, existing center groups, floating ownership, zoom commands and layout persistence. No new animation, hover activation, shortcut or tab styling. Phase 245 owns side text orientation and overflow.

## Decisions

- Use Workbench’s existing Rails state and pane identity as the sole preview owner. Route user-visible collapsed tabs through the same activation path, including restored closed strips. Avoid exposing a second Kit strip that reopens the dock. Preserve Toggle Dock as a reversible whole-edge command and remember original splits, ordered siblings, active members and desired sizes. Avoid touching dependency sources.
- Keep the existing clipped overlay inside available bounds, at most 80% along its opening axis. Retain the 34-unit header, Body title, Float, Dock and Close actions, active rail highlight, accessible expanded state and visible keyboard focus. Reflow on resize or app zoom without changing the underlying split sizes. Persist collapsed placement only.
- Treat the pane, header and owned transient controls as one focus scope. On keyboard departure or window deactivation, recheck the settled destination before dismissal. Account for menus or native prompts that temporarily take focus outside the pane tree. Recheck after completion. Ignore temporary focus gaps on open and let rail presses own their toggles. Do not consume the destination action or redirect its focus on successful dismissal.
- Route dismissal and switching through existing draft guards. A veto leaves the editor and its input recoverable. Preserve normal editor commit and cancellation rules. Bind deferred checks to the current owning workbench, window, pane and opening instance. Retire them on dismissal, replacement, pin, float, close, reset or teardown. Reopening the same pane must invalidate an earlier callback.

## Risks / Trade-offs

Kit can restore closed layouts with several split groups. Flattening their origins loses order on restore. A raw blur listener can dismiss during child focus transfer or before a rail click, then immediately reopen the same tab. Test actual input and delayed callbacks alongside layout state. Native prompt behavior needs a real-window check.

## Constitution and license review

Original GPL-3.0-or-later desktop work. Electron and Kit are behavioral references. Reuse existing controls, icons, fonts and GPUI focus services across macOS, Linux and Windows. No new assets, dependencies, native bindings, Node requirements, helper responsibilities, packaging or notice changes. No project mutation, XML, playback or grant changes. Record platform gaps separately.

## Comparison and review

At 53f0a3c96, disposable Electron profiles on macOS with examples/soundObjects/pianoRoll.blue in dark mode at 2× gave a 40 CSS pixel side rail and 36 pixel bottom rail. Checked Mixer and Output at 1200×768 and 100% and 900×650 and 120%. Output toggled alone, an outside press dismissed it and group restore returned both. Tab to the previous marker and focusing the ruler left it open. Blue will also dismiss on actual focus departure at the owner's request. Native activation could not be established from those captures. After dismissal keep the original active panel on restore, preserving Rust’s temporary visit behavior. Electron remembers the last preview.

Keep the parked subset independent of temporarily hidden splits on the same edge. Exercise the saved collapsed bottom dock with separately minimized Mixer and Output from workbench/preferences/tests.rs. Check that Toggle Dock stays enabled, explicit Window reveals still work and Shift+Escape pins before zoom. Keep preview state out of saved preferences.

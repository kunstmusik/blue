## Context

The reported right dock is about 366 logical units wide. Its two visible tabs end next to the controls. GPUI Component 1.0.0 reserves a minimum 4 rem for the trailing drop target and translates only line-based vertical wheel events. That accounts for the visible blank tail and leaves vertical trackpad gestures unsupported.

## Goals / Non-Goals

Help composers discover and reach additional panels without changing the active editor. Keep all group controls and layout commands. Exclude minimized rails, editor-internal tabs and changes to persisted layouts.

## Electron UI reference

Inspected the retained running Electron Sine captures for the Phase 235 Score at 1200 × 768 at 100% and 900 × 650 at 120%, macOS dark 2×. In packages/blue-app/src/renderer/components/workbench/WorkbenchShell.tsx at 0ad8213f0, Dockview hosts the row. Under transport, Score and Project Properties run left to right with close marks, blue selection edge and the canvas below. Use that hierarchy. The user's two jno60 screenshots and tested overflow study establish the narrower case with Score Object Properties, Undo History and Libraries, then grip, zoom and menu. Preserve Blue's Callout 12/15 Semibold, compact hover close and active edge. Add directional fades and chevrons in roughly 20–24 unit targets at the scroll viewport only. Hide unavailable directions, retain a separate focus cue and avoid extra chrome when everything fits.

## Decisions

Use the public DockAreaRenderer and TabGroupRenderer hooks with Kit's dock skin and TabBar. Keep the dock model, identity, actions, split layout and project frames intact. Each group owns a transient scroll handle and reveal state. Derive visible directions from actual laid-out bounds, handle pixel and line deltas once, recheck on layout and reveal selection changes without pulling a browsing user back. Keep empty space flexible, allow end placement by drag without reserved scroll range. Use GitHub longbridge/gpui-kit public APIs at 1.0.0. The default tab renderer's scroll handle and drop spacer are private. A future upstream customization hook could reduce local presentation code.

## Risks / Trade-offs

Check a precise fit, partial tabs, both scroll limits, dominant-axis wheel and trackpad input, activation, held or stale gestures, keyboard navigation, hover-close, moving tabs, resizing and independent floating groups. The group owns its listeners and no asynchronous completion may act on another group. No change to audio, saved project state or project history.

## Constitution and license review

Checked before research and after design. Original Blue desktop work under GPL-3.0-or-later with existing Apache-2.0 GPUI Component APIs. No third-party source or assets to copy. No new runtime, build, packaging or Node dependency, native service, helper, notice or inventory change.

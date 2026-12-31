# Design

## Context

The slideout in `workbench/rail.rs` receives the underlying dock’s desired extent and has no resize target of its own. A press near the coincident edge can reach Kit’s dock handle.

## Electron UI reference

At `dda3312a9`, `packages/blue-app/src/renderer/components/workbench/AuxiliarySlideout.tsx`, `auxiliary-layout-model.ts` and `packages/blue-app/src/renderer/styles/index.css` define a 6 px inner hit strip, horizontal or vertical resize cursor and window-level pointer tracking. The dark slideout has a fine border, a 34 px header with title, edge-specific dock icon and X, then panel contents. The retained Electron screenshot `electron-smallMixerTopComponent.png` shows the Sine Phrase timeline above Mixer, its header aligned over the strip controls and the Mixer and Output rail below. The Phase 230 reference series uses macOS Retina 2×, dark, 900 × 650 at 120% and 1200 × 768 at 100%. The small image is cropped. For the follow-up comparison, the isolated Electron slideout and GPUI visual test app both show a resized disabled Mixer with a single Master at both sizes. The Electron store supplies the corresponding Mixer state. GPUI adds Float and leaves the rail visible below the preview.

## Goals and limits

Preserve the Rust header, Callout label and Float, Dock and Close controls. Add a zoom-scaled 6-unit hit target on the inner border with resize cursor, hover and keyboard focus feedback. Keep the 80% workspace cap so transport and the other panels remain accessible at high zoom. Use Electron’s 180-unit bottom and 240-unit side minima where space permits. A preview is transient. Resizing never writes project data.

## Decisions

- Follow the [NetBeans behavior referenced in Phase 362](../../roadmap.md#phase-362--independent-resizing-for-minimized-panel-previews) for separate sizes per panel and edge. Electron stores one size per group, which loses the requested distinction after docking two panels together.
- Workbench owns the committed logical sizes in its existing layout preferences. Store optional stable panel names, edges and sizes with the v1 snapshot. Validate the entire plan before applying, reject duplicates and invalid bounds, and reset alongside the layout. Keep the existing coalesced worker and never persist the open preview or an in-progress drag.
- Bind the shared GPUI splitter capture to a focus handle belonging to one preview opening. Derive pointer deltas from the measured initial geometry with opposite signs for right and bottom. Release commits once. Escape, focus loss, exit, stale frame, zoom or a presentation change discard provisional movement. Preserve existing dismissal and draft guards. Kit retains ownership of the underlying dock.
- Verify coincident splitters with three docked tabs, opposing side drags, changed scale, competing commands, save and reopen. Check the same Mixer interaction visually at the two reference sizes on each available desktop.

## Risks and trade-offs

Layout constraints can clip a remembered size. Use the visible initial size when dragging and keep the unclipped preference until a deliberate change. Pointer capture must work even outside the original preview. Window and focus ownership must survive rapid switches without accepting an old callback.

## Constitution and license review

Original Rust work inside the desktop GPL-3.0-or-later scope. Electron and the NetBeans behavior in the roadmap are references only. No imported code, assets, new runtime, build or packaging dependencies, Node helpers, native bindings, notice or distribution changes. Workbench owns UI state independently of project history and XML. Rechecked the design against the constitution and delivery guidance.

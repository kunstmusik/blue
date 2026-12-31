## Context

[Phase 355](../../../specs/rust-development/evidence.md#phase-355-linux-composition-diagnostics) found much higher dense edit costs with the Score showing. At `da39aa7cc` a two-second Apple silicon sample starting in step four found 281 of 1,161 samples of the test thread under the timeline layer's object child construction. This is an unoptimized diagnostic. Compare unprofiled runs of the same binary configuration before drawing conclusions.

## Goals / Non-Goals

Reduce work per edit without changing displayed content, interactions, styling or the project model. Keep stationary progress isolated and leave audio clips and Pattern grids alone.

## Decisions

Use the current horizontal scroll and zoom geometry. Preserve full lane assignment, hit records, indices and scroll extents. Keep boundary objects and interaction owners available. Reconcile the measured viewport when layout changes. Avoid caching listeners because they capture revision, window and edit scope. Avoid skipping the entire render because the range and reveal must still change.

Render an extra half viewport at each edge. Keep every control when the width is unknown, placement or Multi Line interaction is active, or a structure menu remains open. Keep the Track copy target mounted independently. Prepaint can clamp both scroll handles to the same new offset. Request a follow-up frame on that change even if the header and body agree.

On a menu-invalidating scroll, revoke the menu generation and return focus only if the old dispatch tree still identifies the popup or its descendant as focused. Retain the menu through deferred dismissal. Deferring the focus check too loses the old focus path before dismissal. Preserve current focus if it has moved elsewhere.

## Risks / Trade-offs

Test both edges, changing bounds, large scroll jumps, drag, focus and history. Keep edit correctness independent of timing. The work to compute lanes and hit geometry still scales with total content.

## UI scope

No visible change. Styling and settled geometry remain identical. A large resize may need a follow-up frame to populate newly exposed controls. Preserve existing GPUI typography, colors, geometry, hover and input. Check on-screen bounds and behavior in ordinary headless tests. No new visual port.

## Constitution and license review

Original GPL-3.0-or-later work in the existing desktop scope. No new runtime, build or packaging dependencies, Node requirements, services, assets or third-party material. Keep project ownership, permissions and history unchanged.

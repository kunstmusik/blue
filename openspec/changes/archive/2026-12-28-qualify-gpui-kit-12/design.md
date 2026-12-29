## Context

Kit 1.2 changes key activation, popup selection, layer ordering and composition on blur. A trial found 23 incompatibilities with the existing desktop tests.

## Goals / Non-Goals

Qualify the desktop dependency against the existing desktop-workbench requirements. Keep packaging, project data and host authority unchanged.

## Electron UI reference

Use the [Phase 178 captures](../../../specs/desktop-workbench/visual-audit.md) and the later panel refresh of `packages/blue-app/src/renderer/components/workbench/panels/ScoreObjectEditorPanel.tsx` at ecbd0b403. On macOS with a dark profile, Retina 2× and a disposable copy of sine.blue, the wide (1200 × 768, 100%) and constrained (900 × 650, 120%) captures put Test above the numbered score text. Verify the same selection and action placement. Preserve the current Rust tab strip, tool sizing and Body labels.

The desktop keeps a rejected preedit focused by showing the existing warning notification in place of a modal. This is intentional because opening a modal would finalize the marked range in Kit 1.2. Checked popups initially highlight the current value. Kit fades a disabled checkbox label as a unit. A focused checkbox or button receives Enter before a surrounding dialog. Verify these transient states by dispatch and text probes separately from screenshots.

## Decisions

Use the exact same Kit for tests and production. Exercise full button presses including release, checked menu navigation from the current value and safe cancellation. Preserve owner-specific draft guards before focus moves. The frame owns title bar placement and the active modal owns keyboard dispatch. Verify rendered roles, accessible names, disabled colors and active states against the established palette. Do not change project history or run user scripts.

## Risks / Trade-offs

A test relying on an incidental number of arrows can select a different command. Prefer explicit navigation and assert the actual outcome. Treat unconfirmed text and permission defaults as production risks. Check both focused regressions and the complete desktop suite.

## Constitution and license review

Principles I, III–VI apply. [Kit 1.2.0](https://github.com/longbridge/gpui-kit/tree/418ca9386eed10fc33e1d2bf778fb987180366b5) uses Apache-2.0. Keep GPUI 0.3.0, check the desktop inventory and bundled Lucide ISC and Feather MIT notices. No new service, build tool, packaging dependency or Node requirement.

## Migration Plan

Revert both lockfiles, their inventories and the corresponding source changes together if integration fails. No project migration is required.

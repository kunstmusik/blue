## Context

Existing frames vary from a four-unit radius to Kit defaults, with several fills and edges and a mix of fixed and scalable padding. The active unify-dialog-and-transient-typography change records why plain Kit titles must remain strings.

## Electron UI reference

At 9e26a0e7e, `packages/blue-app/src/renderer/components/dialogs/ConfirmationDialog.tsx` uses a dark overlay, bordered panel, 16-unit inset, bold Title 2, Body message and right-aligned wrapping actions in caller order with an eight-unit gap. Its primary and destructive actions have distinct fills. The existing Phase 335 comparisons and Phase 351 headless checks cover related surfaces. The [matched macOS dark captures at 2×](../../../../apps/blue/audit/dialogs.md#dialog-actions-at-2) show the ruler editor on a disposable Sine project at 1200×768 at 100% and 900×650 at 120%.

## Goals / Non-Goals

Standardize frames and emphasis. Preserve keyboard focus, action order, disabled states, existing icon choices and each owner’s close policy.

## Decisions

Use the dialog background, structural divider, eight-unit radius, scalable 16-unit padding and no entrance motion. Keep zero padding for edge-to-edge custom content and the existing viewport positioning of the Effect editor. Retain each form's close-button choice. Use Body actions at the existing control heights, Cancel before OK, and Kit primary emphasis for affirmative edits. Keep destructive and permission decisions separate. Preserve custom Title 2 headings and Kit accessible names.

## Risks / Trade-offs

Padding affects available content size and scroll boundaries. Exercise constrained views and zoom. The native prompt and unmodified Kit title metrics remain separate.

## Constitution and license review

Original GPL-3.0-or-later Rust work in the existing desktop component. No new runtime, build or packaging dependencies, assets, host integrations or notices. No project, playback or permission changes.

## Focused verification

On the macOS GPUI test backend, the first ruler probe found that Kit kept the outline modifier even after applying primary emphasis. Apply the outline only to secondary actions. The corrected timing, preset, effect, style, permissions, Python instrument preview and related filters passed 145 cases with three opt-in engine cases ignored. A second selection passed 70 cases including the further strengthened ruler check, MIDI Import, Tracker columns, Score preview and layer manager. The selections overlap.

At 900×650 and 120% the populated ruler test checks the painted frame fill, edge and scaled corner radius at the dialog bounds, the accessible button roles and order, nested Body foreground colors and unchanged project on Escape. Run `pnpm rust:ui:test populated_ruler_settings`. Keep existing owner-specific layouts for full-width editor bodies and close controls. Generated Instrument now uses the shared helper with its plain Kit title and explicit dismissal. The offscreen comparison covers the ruler layout. Installed input and assistive technology checks remain separate.

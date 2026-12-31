## Context

At `7ccd58da3` the GPUI app has macOS-only physical input, a separate managed audio transport for macOS and Linux, and platform conventions such as native menus with in-window alternatives. These need different follow-up work.

## Goals / Non-Goals

Make service selection and platform limitations visible to authors and reviewers. Preserve useful native integration. MIDI backend evaluation, hardware tests and platform builds belong to their own changes.

## Decisions

Use existing design, Checks and Review fields for changes to native services. Compare existing abstractions, maintained portable libraries and any direct OS integration. Count the safety and lifecycle obligations of custom code even when it adds no crates. Keep a dated inventory with the Rust development evidence and link to it from delivery guidance.

## Risks / Trade-offs

A shared API may still rely on different backends, system packages or permissions. Record static evidence separately from builds, device tests and end-to-end playback. Scope the inventory to this checkout's Rust desktop and relevant native boundaries.

## UI scope

No visible change. This change only affects contributor instructions and recorded evidence.

## Constitution and license review

Principles I, IV and VI preserve the portable model and native execution boundaries. Original GPL-3.0-or-later documentation uses existing in-repository sources. No new runtime, build or packaging dependencies, copied code, notice changes or new execution permissions.

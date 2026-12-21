## Context

Realtime playback currently forces the default output regardless of the user’s preferences.

## Goals / Non-Goals

Discover available drivers and output devices explicitly and persist a validated selection for future qualified project playback. Cover stale and failed scans, unavailable selections, cancel, reset, conflicts and option dispatch. Preserve offline and managed capture output.

## Electron UI reference

Compare packages/blue-app/src/renderer/components/settings/RealtimeRenderSettings.tsx at dd1944e88. Capture screenshots using the dark settings window at normal and constrained sizes, 100% and 120% zoom. Preserve draft, default, reset, apply and cancel patterns. Keep explicit native scans and the separate GPUI preferences profile.

## Decisions

Retain separate desktop settings. Validate output IDs, avoid raw options, and use the existing Blue Engine discovery interface. Keep input enablement and physical routing qualification separate.

## Risks / Trade-offs

Driver or device selection — When a user commits an eligible choice, a new supported playback request uses the exact selection and an existing run remains unchanged.

Unavailable device — When a saved choice is missing, the selection remains identifiable and cannot silently select a different device.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.

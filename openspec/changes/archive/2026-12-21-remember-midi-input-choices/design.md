## Context

Saved MIDI input preferences are absent from the desktop.

## Goals / Non-Goals

Persist MIDI input choices separately from the active connection and require explicit discovery and reconnection. Test disabled, unavailable and same-name inputs, draft cancellation and held-note release.

## Electron UI reference

Compare packages/blue-app/src/renderer/components/settings/MidiSettings.tsx at dd1944e88. Capture screenshots using the dark settings window at normal and constrained sizes, 100% and 120% zoom. Preserve draft, default, reset, apply and cancel patterns. Keep explicit native scans and the separate GPUI preferences profile.

## Decisions

Use backend identity separately from display names. Keep scan lifetimes and existing connection ownership. No hidden enumeration or automatic connection.

## Risks / Trade-offs

Disabled input — When a user commits a disabled input, the active source releases any held notes and cannot reopen until enabled.

Reconnect — When a saved input reappears, the app requires a fresh connection decision.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.

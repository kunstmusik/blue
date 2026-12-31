## Context

The transport does not expose native shared pause or resume.

## Goals / Non-Goals

Expose Pause and Resume in the primary transport for the supported shared owner. Test confirmed state, pending clicks, session ownership, release and resumption against the engine and Electron.

## Electron UI reference

Use packages/blue-app/src/renderer/components/menu-bar/PlaybackControls.tsx at 5c97b8d1d. Electron screenshots captured on dark macOS, 1200×768 at 100% zoom and 900×650 at 120% zoom, 2×, show active Pause in the primary slot during playback and Play with Resume playback title on pause. Match that slot, ordering, frozen clock and enabled state on the same scheduled PianoRoll project. Record differences.

## Decisions

Use existing sequenced shared control and observed native run ownership. No automatic selection of unrelated graphs, new protocol, script execution or external services. Stop on teardown and reject invalid or stale ownership. Keep unsupported profiles explicit.

## Risks / Trade-offs

Pause — When the confirmed playing session pauses, the displayed action and frozen position reflect the native transport.

Ownership — When a callback refers to a previous run, it cannot change the new transport.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.

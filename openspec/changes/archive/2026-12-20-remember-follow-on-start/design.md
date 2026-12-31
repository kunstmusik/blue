## Context

Follow on start can differ from the ordinary follow preference.

## Goals / Non-Goals

Persist both follow preferences and apply the start rule to a confirmed new performance. Retain compatibility with existing settings and preserve failed-start behavior.

## Electron UI reference

At 9462c9ae8 inspect packages/blue-app/src/main/application-menu.ts and packages/blue-app/src/renderer/components/workbench/panels/GeneratedCsdModal.tsx. Electron captures on macOS with sine.blue, dark, 2×, 1200×768 at 100% and 900×650 at 120% show an 80% centered dark dialog (960×614 and 600×433 CSS px), Generated CSD header, close X and read-only numbered editor. Project lists disk, realtime and file generation in that order. File groups render, play and open. Playback has adjacent follow toggles. Tools opens the existing Effects filter in Libraries. Keep the GPUI menu split and native controls, check actions and focus in both sizes.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Preferred start — When follow-on-start is enabled and follow was saved off, a confirmed performance starts following without overwriting the saved choice.

Disabled — When follow-on-start is off, a new performance uses the saved follow choice.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.

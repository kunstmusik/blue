## Context

Users need to hear or locate a completed disk render directly.

## Goals / Non-Goals

Offer Render to Disk and Play and Render to Disk and Open beside Render to Disk. Use the existing Audio File Player and Electron’s reveal fallback without external command execution.

## Electron UI reference

At 9462c9ae8 inspect packages/blue-app/src/main/application-menu.ts and packages/blue-app/src/renderer/components/workbench/panels/GeneratedCsdModal.tsx. Electron captures on macOS with sine.blue, dark, 2×, 1200×768 at 100% and 900×650 at 120% show an 80% centered dark dialog (960×614 and 600×433 CSS px), Generated CSD header, close X and read-only numbered editor. Project lists disk, realtime and file generation in that order. File groups render, play and open. Playback has adjacent follow toggles. Tools opens the existing Effects filter in Libraries. Keep the GPUI menu split and native controls, check actions and focus in both sizes.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Completion — When the selected destination is published, the requested action uses that completed file once.

Cancellation — When publication fails or is cancelled, no playback or reveal occurs.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.

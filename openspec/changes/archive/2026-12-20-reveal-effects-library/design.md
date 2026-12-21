## Context

The Effects Library shortcut should reach the shared workspace.

## Goals / Non-Goals

Route Tools → Effects Library through the existing project library panel with the Effect filter. Use the existing activation and focus logic for closed or detached panels.

## Electron UI reference

At 9462c9ae8 inspect packages/blue-app/src/main/application-menu.ts and packages/blue-app/src/renderer/components/workbench/panels/GeneratedCsdModal.tsx. Electron captures on macOS with sine.blue, dark, 2×, 1200×768 at 100% and 900×650 at 120% show an 80% centered dark dialog (960×614 and 600×433 CSS px), Generated CSD header, close X and read-only numbered editor. Project lists disk, realtime and file generation in that order. File groups render, play and open. Playback has adjacent follow toggles. Tools opens the existing Effects filter in Libraries. Keep the GPUI menu split and native controls, check actions and focus in both sizes.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Repeat — When the user opens Effects Library twice, one editor is focused with the effect filter active.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.

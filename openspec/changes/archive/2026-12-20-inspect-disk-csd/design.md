## Context

The automatic generated tab does not provide the explicit disk inspection command.

## Goals / Non-Goals

Display the requested disk or realtime CSD in a read-only dialog from the current project. Bind Cmd/Ctrl+Shift+G for disk. Preserve unaccepted drafts, handle errors and cancellation without publishing stale output.

## Electron UI reference

At 9462c9ae8 inspect packages/blue-app/src/main/application-menu.ts and packages/blue-app/src/renderer/components/workbench/panels/GeneratedCsdModal.tsx. Electron captures on macOS with sine.blue, dark, 2×, 1200×768 at 100% and 900×650 at 120% show an 80% centered dark dialog (960×614 and 600×433 CSS px), Generated CSD header, close X and read-only numbered editor. Project lists disk, realtime and file generation in that order. File groups render, play and open. Playback has adjacent follow toggles. Tools opens the existing Effects filter in Libraries. Keep the GPUI menu split and native controls, check actions and focus in both sizes.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Distinct profiles — When the project has distinct sample rates, each action shows its own generated text without starting playback or writing a file.

Dismiss — When the user closes the dialog during compilation, work is cancelled and cannot reopen the dialog.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.

## Context

The native menus and keyboard routing miss frequently used Electron shortcuts.

## Goals / Non-Goals

Route playback, loop and project close commands through the owning project and scope marker shortcuts to Score focus. Verify focus and modal behavior, dirty close, same-input desktop composition and playback, and matched visual references.

## Electron UI reference

Compare packages/blue-app/src/main/application-menu.ts and packages/blue-app/src/renderer/stores/playback-store.ts at 2c240bae4. Compare offline screenshots of the same Score and toolbar at 1200×768 / 100% zoom and 900×650 / 120% zoom. Preserve native menus and local close.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Transport — When F9 reaches a project with active playback, the command follows the transport state without starting a competing run.

Project close — When the project shortcut is pressed from a floating frame, the owning project handles dirty changes and cancellation.

Editing — When brackets are typed outside focused Score, the Score markers stay unchanged.

## Constitution and license review

Original work in the existing GPL-3.0-or-later scope. No new runtime, build or packaging dependencies, helper operations, Node launches or assets. Existing notices apply.

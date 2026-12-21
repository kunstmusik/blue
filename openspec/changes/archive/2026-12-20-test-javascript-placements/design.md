## Context

Script editors currently report the missing runtime even for controlled JavaScript projects.

## Goals / Non-Goals

Test only the selected JavaScript placement and its initialization in a fresh granted session. Use the current draft without committing it and discard cancelled or stale results.

## Electron UI reference

At 7f3279240 compare packages/blue-app/src/renderer/components/workbench/panels/score-object/editors/JavaScriptObjectEditor.tsx with the saved macOS Electron captures at 1200×768 and 900×650, 2× display, 100% and 120% zoom. Keep Process on Load and Test aligned in the compact header. Reuse the Generated Score dialog and the desktop pending Cancel action.

## Decisions

Preserve existing contracts outside this scope. Keep host I/O and lifecycle in the host and preserve cancellation and failure diagnostics.

## Risks / Trade-offs

Current placement — When the user requests Test on an authorized placement, only that placement runs and a read-only score appears.

Retirement — When the placement changes or the request is cancelled, no late result can replace the current preview.

## Constitution and license review

Original GPL-3.0-or-later host and desktop changes. Enable the native host’s existing pinned rquickjs 0.15.0 feature, including QuickJS-NG, in the desktop build. Ship both MIT notices from rust/licenses and verify the resolved dependency inventory. No Node dependency, helper operation or new service. Principle IV changes with explicit project-owner approval.

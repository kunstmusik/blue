# Phase 37 design

## Context

Opening a panel should find the existing editor and draft in this project even after the tab moves or closes. The old shell offers only Output and dock visibility commands.

## Electron UI reference

Inspected `packages/blue-app/src/shared/workbench-menu.ts`, `packages/blue-app/src/main/application-menu.ts`, `packages/blue-app/src/renderer/components/workbench/WorkbenchShell.tsx` and renderer `styles/index.css` at `21c52466c`. Running macOS Electron reference capture of a disposable `examples/soundObjects/pianoRoll.blue` with the first roll at beat five selected, dark theme, 1200 × 768 logical pixels at 2× display scale and 100% zoom, 312 and 232 px lower panes. Score precedes Project Properties in the upper tab row. The lower Score Object Editor has an active blue edge, close and pin controls with Mixer and Output below. The dark tab strip is about 35 px high. Orchestra is absent until requested. The native Window menu nests Editors, Properties and Output. Keep Kit’s zoom button, the Rust generated source and project diagnostics. Do not advertise missing editors, Mixer or REPL.

## Decisions

Keep a stable panel key independent of titles, GPUI entity IDs and editable project identities. Use the same key for descriptors, routes and commands. Preserve live tab groups and order in Kit. Remember their latest locations at transitions. Restore the last surviving group and index with an edge fallback. Close hides a view without dropping its entity. Use the existing command path for programmatic selection without stealing editor focus. Expose only commands backed by the active workbench. Keep standalone source protection and the project close prompt.

Adopt Java Blue 3ca3f405 panel accelerators from the roadmap where panels exist. Cmd/Ctrl+7 goes to the current Project details editor. Keep the existing project-specific details dock, editable selected score editor and Generated CSD. Open Orchestra and object properties on demand. Defer additional edge controls, floating and persistence to their separate changes. Measure timeline work before changing invalidation.

## Risks and recovery

Keep a single project editor, history, pending draft and player. Only the owner may accept callbacks for live panels. Exercise loss of focus, stale requests, close and recovery. Roll back the desktop change independently of project data.

## Constitution and license review

Reviewed the UI, ownership and lifecycle boundaries before research and after design. Original GPL-3.0-or-later desktop code. Internal Electron serves as the behavioral and visual reference. Use the pinned Apache-2.0 GPUI and Kit APIs with existing notices. No imported source, assets or changes to project execution.

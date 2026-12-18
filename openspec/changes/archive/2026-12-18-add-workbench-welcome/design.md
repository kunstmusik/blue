## Context

Electron at `414821b75` uses `packages/blue-app/src/renderer/App.tsx`, `components/welcome/WelcomeScreen.tsx`, `stores/settings-store.ts` and `styles/index.css`. A fresh profile and a restart with one project at 1200 logical pixels, 100% app zoom and Retina 2× show a disabled transport, centered Blue heading, description, two primary buttons and an optional list. Each item shows its filename and path.

## Goals / Non-Goals

Use the welcome view for a launch with no argument. Keep existing commands, editor windows, direct file modes and app zoom. Do not add automatic project loading, Java opt-in, new project templates, a permissions system or Electron settings migration.

## Decisions

- The welcome view has no project, editor or player. Reuse the transport presentation with disabled controls. Start a project in that window only when a choice succeeds. The normal workbench still opens additional independent windows. Use the native macOS menus and separate menu row elsewhere.
- The welcome view owns its picker. One outstanding request is allowed. Cancellation and errors leave it usable. Closing or replacing the view discards stale responses. A missing or invalid recent path produces an actionable message. Never substitute an untitled score on failure.
- The application owns ten recent .blue paths, newest first. Opening an editable file, saving, and Save As promote the resulting path once, only on success. Exclude unnamed projects, source buffers and read-only previews. Store no file contents, permissions or runtime options. Preserve native path identity and only use display strings to draw labels.
- Keep persistence separate from Electron and independent of document save success. Reject malformed settings without blocking startup. Replace the preference file atomically. A remove action only forgets the path. Keep long lists usable at large zoom.

## Risks / Trade-offs

A stale native picker can open a second window or a failed save can pollute the list. Exercise cancellation, stale responses, close and quit, successful and failed saves, restart and remove. Compare both list states with Electron. Use a disposable settings location for probes. Direct read-only launches stay out of the list because a recent click means opening for editing.

## Constitution and license review

New desktop code stays within Blue GPL-3.0-or-later. Use existing GPUI Kit Lucide assets and retain their ISC and Feather MIT notices. The desktop host owns settings and filesystem access. No new runtime, permission or format changes.

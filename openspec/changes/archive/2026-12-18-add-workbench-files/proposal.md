## Why

Phase 11 should let a composer start, edit, save and reopen a Blue project directly in GPUI. Today the no-argument launch is a standalone Csound demo, and opening a project for editing requires the command line.

## What Changes

- Launch an editable untitled project with a short playable score. Keep the Csound demo available from File.
- Provide native New, Open for Editing, Save, Save As and close actions with keyboard shortcuts and an in-window File menu. Each opened project has its own window.
- Protect drafts, previous saves, competing writes and late picker replies. Limit Save As to unused filenames.
- Keep positional projects read-only, raw sources in memory and Java execution explicitly scoped to the launched project. Defer external-command permissions until the desktop reaches Electron parity.

## Capabilities

### Modified Capabilities

- `desktop-workbench` gains a project file workflow, with the existing `project-editing` save contract intact.

## Impact

Only `apps/blue-gpui`, its tests and desktop documentation change. The desktop host owns file I/O and lifetimes, while the existing Rust document remains canonical. Original GPL-3.0-or-later implementation and template, with the existing Blue data MIT notice. The macOS quit guard uses the already locked objc2 dependency directly. No new file formats or release defaults.

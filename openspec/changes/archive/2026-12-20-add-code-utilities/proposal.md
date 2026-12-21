## Why

Composers need access to reusable snippets, Csound text tools and interactive scripting without changing project history.

## What Changes

- Add the FTable Converter and a guarded .csound7rc editor under Tools.
- Add a Code Repository Editor for the Electron SQLite tree. Protect the root and reject stale writes.
- Register the three project console panels and support explicit Java interpreter sessions where the configured runtime allows. Keep unavailable runtimes diagnosed.
- Exercise dismissal, stale file saves, malformed tables, repository persistence and interpreter isolation.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Code utilities and project consoles.

## Impact

Keep helper access inside native hosts with explicit project Java grants. Keep GPUI JavaScript execution disabled. Never use the Node library helper for these services. File saves require explicit action and optimistic concurrency checks. Do not execute configuration as part of viewing or editing it.

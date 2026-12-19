# Float and dock workbench tabs and groups

## Why

A musician needs to keep an editor visible beside the score on a second native surface. Each panel still belongs to one project, including when a menu, shortcut or project change reveals it.

## What Changes

- Frame owner — Implement native lifetime, tab transfer and guarded returns in `workbench/frames.rs` and its modules.
- Editor owner — Resolve the live editor host for visibility, geometry and editing in `workbench/score_panel.rs` and associated views.
- Workbench owner — Add menu commands and focus routing, then test multi-window behavior, stale operations, shutdown, drafts and playback in `workbench/`.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Float and dock workbench tabs and groups.

## Impact

Desktop UI only. Existing XML, engine and project history contracts remain in force.

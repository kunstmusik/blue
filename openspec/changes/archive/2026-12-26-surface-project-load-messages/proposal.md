# Proposal

## Why

Composers opening older projects need to know what Blue adjusted. The engine log currently interleaves load diagnostics with other messages and Copy All omits them.

## What Changes

- Show the current project's compatibility warning count with a nonmodal View Messages action.
- Keep a separate, copyable Project Messages view inside Output for the life of the loaded document.
- Keep generation failures, notices and the clearable engine log independent.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Distinguish successful load warnings from engine activity and failed loads.

## Impact

GPUI presentation only. Preserve loader behavior, playback, permissions, project history, XML and file actions.

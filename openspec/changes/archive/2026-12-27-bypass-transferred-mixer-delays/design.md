## Context

Electron live-mixer-reconciliation.ts retains a processor on bypass. Native MixerRevisionPublication tracks the separate fade mode and held gain for each retained token. The same identity and authored location must still match.

## Decisions

Reuse the existing Master processing envelope for transferred delays. Qualify bypass independently from cold insertion, copying and removal. Keep revision fencing, ownership, history and stale receipt rejection. Use an independent delayed feedback reference to distinguish paused history from a muted processor that continues running.

## UI scope

No visible change. The existing bypass command and project history remain the interface.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later scopes. Blue's Electron and native engine sources are behavioral references. No new runtime, build or packaging dependencies, assets, platform integration, native bindings, helper responsibilities, Node dependency or grant. Check engine behavior only with controlled silent fixtures. Retain existing supported platform paths and failure handling.

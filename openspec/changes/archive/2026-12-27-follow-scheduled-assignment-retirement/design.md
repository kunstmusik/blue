## Context

Electron live-orchestra-reconciliation.ts and historical spec 131 distinguish the lifetime of a sounding note from ownership of later attacks. The Rust scheduled worker already serializes body and Score changes. The ordinary routed pass has no editable bank.

## Decisions

Use the scheduled queue, current run and document revision to decide whether the host should transition the original owner. Only the worker can promote an acknowledgement. Avoid shadow application of a body edit, replay of a stale command after unrelated edits, or a second control lease. Stop, pause, replacement, failed publication and Undo must remain safe. Existing notices explain unsupported changes. Preserve the ordinary routed fallback and independent Track handling.

## UI scope

No visible change. Retain the existing Use action, remove command, history, status and Output paths.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later scopes. Blue's Electron and native engine sources are behavioral references. No new runtime, build or packaging dependencies, assets, platform integration, native bindings, helper responsibilities, Node dependency or grant. Check engine behavior only with controlled silent fixtures. Retain existing supported platform paths and failure handling.

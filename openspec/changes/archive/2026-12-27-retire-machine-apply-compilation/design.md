## Context

At 4ad8078f7 Workbench checks the playback token before entering compile_plan. Once inside, a host sees its own cancellation flag. Stop signals that flag but poll_server can remove a finished worker and its live state without doing so. A stale result is already refused, but a script may continue running.

## Decisions

Player owns one active server run. On the UI thread, drain the same Machine compilation flags when taking the terminal worker as on Stop, before dispatching its success, failure or panic outcome. No new run can be admitted while the old server is installed. Keep loop iterations within a continuing run distinct from terminal worker exit. Observation failures already retire through Stop. Do not call Stop on successful completion, which would change playback bookkeeping.

Use independent host flags because revoking a grant must cancel only affected work. Cancellation remains cooperative. Do not wait on a host, change engine admission, retire a healthy performance or start a fallback. Preserve request and run identity, placement, source, revision and permission checks. A late result can remove only its own registration.

Check editable history before taking one owned playback snapshot. Use its document for admission and script needs. On reply borrow the current editable document inside the Player update. No borrow crosses an await. Keep validation on committed state and compilation on the worker.

## UI scope

No visible change. Existing Machine controls, status text and explicit Apply behavior remain unchanged.

## Constitution and license review

The existing private server, user grants and native host continue to own execution under Principle IV. No history, serialization, portable model, engine or platform service changes. Original GPL-3.0-or-later desktop code and tests. No new runtime, build or packaging dependencies, Node sites, helper responsibilities, assets or notices.

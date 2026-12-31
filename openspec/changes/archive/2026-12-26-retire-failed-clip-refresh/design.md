## Scope and ownership

One refresh channel belongs to one playback pass. Its worker prepares a snapshot outside locks. Its engine thread owns publication and records accepted changes before exposing the updated graph. A waiting snapshot, prepared result or fenced retry must still match the latest requested revision. An acknowledgement can arrive after the next edit and must update the baseline for that edit.

Treat lock and wait failure or a worker panic as terminal for this channel. Notify both participants without consulting compromised values. Test loss of authority before and after publication, a stale queued retry, Undo, ordinary cancellation and a clean replacement channel. No fresh request or automatic fallback can use the failed channel.

## UI scope

No visible change. Report terminal errors through existing playback diagnostics.

## Constitution and license review

Original code and tests under existing GPL-3.0-or-later coverage. No new dependency, asset, notice, runtime service, Node requirement, packaging change, host grant or helper responsibility. Existing project history, cancellation and permission boundaries remain in force.

## Context

`auxiliary/trigger.rs` calls `live_generic_notes`, which accepts one GenericScore with numeric fields, one fixed instrument and at most 64 notes. `workbench/blue_live.rs` prepares synchronously. Electron's `packages/blue-data/src/live/blue-live-trigger.ts` copies the request, sets the time behavior of each target to None, generates through the normal Score path, scales by 60 / tempo, checks timing and fails the whole batch when one target fails.

## Decisions

### Generation

Reuse the Score generator on a detached request, with Electron's time behavior, tempo scaling and target order. Processors run as they do in the Score. A batch is atomic: one failing cell publishes nothing. Generation never changes the project. The note, instrument and field limits are those of the powered session, checked after generation with a message that names the cell. The current 64 note limit is kept only if the engine or client requires it.

### Scripts

Grants stay as they are: command-line options for a trusted project. There is no new permission, prompt or saved grant. Before generation, the request lists the runtimes that its cells need, including nested ones. If one is missing, the batch is refused with no host call. Each batch uses a fresh bounded session with the existing time limits. On-load code follows the rules of the Score path. External stays refused.

### Background work

One worker per project prepares batches. A request records document, revision, port generation and target IDs. The result is published only if all of them still match and nothing cancelled it. Stop, panic, power off, document replacement and close cancel. An edit of a cell discards its pending result. A repeated trigger replaces a pending one and never forms an unbounded queue. Repeat timing follows its existing clock: a batch that is late for its beat is reported and is not played late.

## Constitution and license review

Principle IV: scripts run only under an existing explicit grant, in bounded cancellable sessions, off the UI thread. Principle III: triggering changes no project state. Existing GPL and MIT project sources only. No dependency, asset or C++ change.

## UI scope

No visible change. The Blue Live panel keeps its layout. Only status and refusal messages change.

## Testing

- Differential tests with Electron per sound object type and processor, tempo, multiple targets and failure.
- Zero host calls for an ungranted cell, including a nested script. Cancellation, time limit, stale revision, power off and replacement during generation.
- UI tests: the trigger returns at once, and pending triggers are bounded.
- Opt-in Blue Engine capture of a PatternObject cell and a granted JavaScript cell.

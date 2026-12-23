## Context

`auxiliary/trigger.rs` calls `live_generic_notes`, which accepts one GenericScore with numeric fields, one fixed instrument and at most 64 notes. `workbench/blue_live.rs` prepares synchronously. Electron's `packages/blue-data/src/live/blue-live-trigger.ts` copies the request, sets the time behavior of each target to None, generates through the normal Score path, scales by 60 / tempo, checks timing and fails the whole batch when one target fails.

## Decisions

### Generation

The common Score generator runs on a detached copy of each cell, as in Electron's `prepareTriggerBatch`: time behavior None, generation from zero with no end, p2 and p3 scaled by 60 / tempo, targets in request order. Seconds and measure based timing is resolved against the project first. A batch is atomic. Generation never changes the project.

The 64 note limit stays because the engine client imposes it (`MAX_VOICES`, for one batch and for all outstanding voices). The client also allows 64 p-fields after p3 and quoted strings of 1,024 bytes. Preparation checks these after generation and names the cell. It checks only the form of p1, because global instr statements and Live Code can define instruments. The engine rejects a whole batch that names a missing instrument and reports it in the playback messages without the cell name.

Electron draws unseeded values from Math.random. The host gives each batch a fresh seed from the standard library, and blue-data takes it as an explicit input, so the same seed gives the same notes. It applies only to unseeded random processors and JMask. Score and disk rendering still require authored seeds. External Scala tuning files have no host resolver in Play, so Live refuses them by name.

Quoted instrument names and string fields are accepted. Python note processors keep the Score path's rejection of quoted string fields. External, Machine, audio, frozen, Lines and Zak objects are refused. Muted and unsoloed layers of a PolyObject generate nothing and need no runtime. A Comment cell now generates no notes instead of failing. The earlier fixed-voice qualification of Live notes is gone.

### Scripts

Grants stay as they are: command-line options for a trusted project. There is no new permission, prompt or saved grant. Before generation, the request lists the runtimes that its cells need, including nested cells, Instances and note processors. If one is missing, the batch is refused with no host call. On Load code is listed first too, and a runtime it needs must also be granted. It runs only for a batch that needs a runtime. Note processor chains of the Score and its layers do not apply to Live cells and do not block On Load. External stays refused.

Electron keeps one script session. Here one session lasts for a powered input run, on the thread that prepares batches. Its interpreters start with the first scripted batch. On Load runs once in it, and manual and repeat batches share it. It ends on power off, a new input run, document replacement or close, a change of grants or On Load code, a failed On Load, a script that was cancelled, timed out or lost its helper, or a JavaScript run that leaves jobs queued or its heap mostly full. A script error alone keeps it. On Load is listed only for a batch that needs a runtime, once per document revision. Each script call keeps the existing time and output limits. A failing On Load script is named as such.

Electron evaluates cells as global scripts, so a top-level `const`, `let` or `class` fails with a redeclaration on the second run. Live improves on this. A JavaScript cell in a lasting session runs as an indirect eval, which gives each run its own lexical scope while `var`, `function` and undeclared assignments stay global. `score` is read inside that scope. The code is parsed alone first so that appending the read cannot complete unfinished code. A later cell no longer sees an earlier cell's lexical names. A `"use strict"` cell follows strict eval and keeps only `globalThis` properties. On Load, Score, Play and the console are unchanged.

### Background work

Each project has one worker thread per input run, at most one running preparation and one waiting request of each kind, manual trigger and repeat. A newer request replaces the older one of its kind. A replaced or edited-over script is left to finish within its time limit and its result dropped, which keeps the session. The replacement waits for it, at most that long for each script call. A request records document, revision and input run, and shares one copy of the document per revision. The result is published only if these still match and nothing cancelled it. The revision covers the target IDs, so a project edit discards a pending result. A manual trigger lost to an edit is reported. Saving the Repeat preference changes no cell, so pending manual triggers are carried over it. Stop, panic, Escape, power off, document replacement and close cancel silently and interrupt scripts. An edit that stops Project Audio still reports the lost manual trigger. Cancellation is checked between cells and between the objects of a cell. One very large native generator is not interrupted within itself.

Repeat saves its preference only after the first batch is prepared. That edit is a preference: the engine advances the document revision and keeps the input lease, so notes already queued stay and Repeat arms on the same lease. Other input edits start a new lease. It then prepares each batch ahead of its beat, so random and script cells regenerate every time as in Electron. A beat with no ready batch is reported and skipped. The late batch is used on a later beat, and the next successful beat clears the report. The repeat timer reads the executor clock, which is the same clock in the application and the controllable one in tests.

## Constitution and license review

Principle IV: scripts run only under an existing explicit grant, in bounded cancellable sessions, off the UI thread. Principle III: triggering changes no project state. Existing GPL and MIT project sources only. No dependency, asset or C++ change.

## UI scope

No visible change. The Blue Live panel keeps its layout. Only status and refusal messages change.

## Testing

- Differential tests with Electron per sound object type and processor, tempo, multiple targets and failure.
- Zero host calls for an ungranted cell, including a nested script. Cancellation, time limit, stale revision, power off and replacement during generation.
- UI tests: the trigger returns at once, and pending triggers are bounded.
- Opt-in Blue Engine capture of a PatternObject cell and a granted JavaScript cell.

## Context

Phase 217 recorded build boundaries. The portable and desktop workspaces still have independent targets. Desktop checks and test installers run in parallel on different runners.

## Goals / Non-Goals

Establish comparable observations for Phases 325–330. Leave Cargo features, test discovery, workflow triggers, installer distribution and application behavior unchanged. No speed threshold or new verification job.

## Decisions

- Keep the command matrix in the delivery guide. Root guidance points to it. Reuse completed checks on the same inputs where the invocation already includes them.
- Measure from command start to exit. Identify the source revision, system, toolchains, commands, cache preparation, warmups and repetition count. Distinguish empty build outputs from warm repeats and a reproducible one-line edit in an isolated copy. Retain individual results, test coverage and target disk use in Rust development evidence.
- Use existing CI job timestamps and conclusions. Report workflow elapsed time separately from the sum of runner durations because jobs overlap. Identify runs, platforms, cache evidence and missing data. Avoid new hosted timing jobs.

## Risks / Trade-offs

Runner variability, contention and partial runs limit comparisons. Keep failures and single samples explicit. Compare matched workloads and coverage before attributing savings. No product performance acceptance follows from these observations.

## UI scope

No visible change. This work documents the verification process and its measured costs.

## Constitution and license review

Checked before research and after design against Principles V and VI. Existing opt-in measurement and ordinary correctness rules remain. Original GPL-3.0-or-later documentation uses repository commands and observations. No new runtime, build or packaging dependencies, Node helpers, assets, notices, inventory or distribution changes.

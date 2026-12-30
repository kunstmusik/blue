## Context

[Run 52704948471](https://github.com/kunstmusik/blue/actions/runs/52704948471) lost two Mac jobs before checkout. The second attempt lost one of them again. Its successful jobs reappear with new job IDs and old start times.

## UI scope

No visible change. Only CI and maintainer reporting change.

## Goals / Non-Goals

Reduce Mac assignments per ordinary push from four to three. Keep the Apple silicon installer on every covered push and PR. Keep hardware tests opt-in. Defer concurrency controls until measurements justify them.

## Decisions

- Share a macos-26 VM for the desktop and host MIDI checks. Keep the workspace directories and feature flags separate. Test the adapter without hardware.
- Handle [completed workflows](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#workflow_run) on Linux using only trusted default-branch code. Desktop builds remain read-only. Limit the listener to the Blue desktop callers. Never consume the contributor checkout, logs, artifacts or caches. Use the GitHub CLI and built-in Node modules.
- Read the [attempt jobs](https://docs.github.com/en/rest/actions/workflow-jobs) and check annotations. Report observed waits and runner seconds separately. Exclude carried jobs from elapsed totals. Keep output limited to known metadata.
- Recheck the current attempt after a delay. Only submit [failed job reruns](https://docs.github.com/en/rest/actions/workflow-runs) when every unsuccessful job is an eligible Mac acquisition cancellation. Keep each push independent for commit-specific installers. Stop on ambiguity, manual cancellation, a superseded PR or attempt, or after two retries. Count manual attempts against the same budget. Keep execution failures available for investigation.

## Risks / Trade-offs

A single Mac assignment covers more work. Annotated cancellations may recur. A missed event or an unfamiliar API response can require manual intervention. GitHub has no atomic attempt precondition for failed-job reruns. Serialize listener jobs per run, repeat the job and annotation checks after backoff and read the latest attempt immediately before submitting. Avoid simultaneous external reruns during that final request. The listener cannot run on a feature branch alone. A read-only report and an explicit local recovery command allow verification before rollout. Remove the listener to disable automated requests.

## Constitution and license review

Rechecked against Principles V and VI. Original GPL-3.0-or-later CI scripts and tests only. No new runtime, build or packaging dependencies, third-party source or distribution changes. No desktop Node service, OS integration, project format or audio policy change.

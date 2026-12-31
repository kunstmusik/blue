## Context

The host links multiple integration executables, including suites with process isolation and a separately discovered live SQLite peer.

## Goals / Non-Goals

Measure time and behavior separately. Keep runtime behavior, features and release policy intact.

## Decisions

Trial grouping seven playback suites in disposable exports. Compare cold and incremental build, focused selection, warm discovery and disk use.

## Risks / Trade-offs

Compare every normalized integration name and ignored flag. Preserve separate process tests and the live SQLite executable lookup. Check filtered and unfiltered runs. Revert the trial if it weakens coverage or does not justify its cost.

## UI scope

No visible change. This measures development tooling on existing application behavior.

## Constitution and license review

Reviewed the independent workspaces and measurement policy before and after design. Original work within the existing license scope. No new runtime, build or packaging dependencies, services, Node helpers, assets or notices.

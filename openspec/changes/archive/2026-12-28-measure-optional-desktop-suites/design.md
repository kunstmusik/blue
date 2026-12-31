## Context

Development builds currently compile opt-in engine fixtures and timing probes alongside ordinary correctness cases.

## Goals / Non-Goals

Measure time and behavior separately. Keep runtime behavior, features and release policy intact.

## Decisions

Compare a disposable desktop build with live-engine-tests and performance-tests features against the same test binary without gates. Preserve explicit runtime opt-in and hardware guards.

## Risks / Trade-offs

Compare enabled and ignored discovery by name, measure relinking after an edit, and lint all retained combinations. Require documented commands and CI compilation before adopting any gate. Revert the trial if it weakens coverage or does not justify its cost.

## UI scope

No visible change. This measures development tooling on existing application behavior.

## Constitution and license review

Reviewed the independent workspaces and measurement policy before and after design. Original work within the existing license scope. No new runtime, build or packaging dependencies, services, Node helpers, assets or notices.

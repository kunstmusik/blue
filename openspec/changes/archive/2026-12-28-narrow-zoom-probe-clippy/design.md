## Context

CI runs two all-target desktop Clippy passes. Only the second enables the optional zoom harness.

## Goals / Non-Goals

Measure time and behavior separately. Keep runtime behavior, features and release policy intact.

## Decisions

Compare the two zoom invocation scopes in the same export after default Clippy. Narrow only if the binary checks all probe code and the saved work is measurable.

## Risks / Trade-offs

Verify the default linked app, default test lint and platform workflow assertions. Preserve named Windows cases, full suites, MIDI, the live SQLite peer and Chromium WASM. Revert the trial if it weakens coverage or does not justify its cost.

## UI scope

No visible change. This measures development tooling on existing application behavior.

## Constitution and license review

Reviewed the independent workspaces and measurement policy before and after design. Original work within the existing license scope. No new runtime, build or packaging dependencies, services, Node helpers, assets or notices.

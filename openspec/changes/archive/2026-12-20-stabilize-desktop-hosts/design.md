## Context

A failed helper must release its caller without disclosing input or replaying uncertain writes. Guard the reviewed Node dependency boundary.

## Goals / Non-Goals

Exercise slow helpers, rapid requests, cancellation, restart, flooding and failure without credentials or XML in diagnostics. Check malformed option lengths, shutdown and poisoned waits while preserving the 4.3.5 pin. Audit Node entry points, dependencies and packaged artifacts with positive and negative cases. Preserve release defaults and unrelated editors.

## UI scope

No visible change. Existing controls and panels remain unchanged. Preserve Electron library behavior and existing presentation.

## Decisions

Retain the existing worker until measurements show contention. Drain stderr concurrently into bounded categories. Check the existing helper exceptions, build commands and artifacts using repository tooling. Fail closed on malformed ZeroMQ values and wake the layout writer even when its queue is poisoned.

## Risks / Trade-offs

Delayed work must not outlive its owner. Exercise failure, replacement and cancellation with deterministic fixtures and distinguish physical or external checks.

## Constitution and license review

Original changes in the existing Rust and GPUI license scopes. No new runtime, build, Node or packaging dependencies. Compare the maintained Electron sources and retain component notices. Keep host operations outside the portable model and apply durable project edits through history.

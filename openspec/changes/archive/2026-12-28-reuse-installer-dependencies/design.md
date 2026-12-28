## Context

The installer jobs missed the release cache on Ubuntu. AppImage extraction also left a tree inside the supposedly empty profile during both recent verification runs.

## Goals / Non-Goals

Measure time and behavior separately. Keep runtime behavior, features and release policy intact.

## Decisions

Separate extraction scratch from the checked profile. Reuse dependency-aware native build inputs while preserving fresh release builds, artifact checks, downloadable per-commit installers, existing push and pull request triggers and superseded pull request cancellation.

## Risks / Trade-offs

Check cold and warm behavior and invalidation, reject a probe that writes to the profile and retain verification of the installed payload and extracted AppRun on Linux. Distinguish workflow simulations from hosted package results. Revert the trial if it weakens coverage or does not justify its cost.

## UI scope

No visible change. This measures development tooling on existing application behavior.

## Constitution and license review

Reviewed the independent workspaces and measurement policy before and after design. Original work within the existing license scope. No new runtime, build or packaging dependencies, services, Node helpers, assets or notices. The verified AppImage runtime and license, Blue, Java and native dependency checks remain mandatory. The test harness continues to use existing Python, shell, workflow and JavaScript tools.

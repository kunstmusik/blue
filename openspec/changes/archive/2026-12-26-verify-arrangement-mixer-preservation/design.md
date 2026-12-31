## Context

Phase 230g-mixer. Opening a historical composition may encounter an assignment without a matching Mixer strip, or a strip whose assignment no longer exists. Automatically reconciling these on activation could delete effects or alter routing.

## Decisions

Compare Java 3ca3f405 ArrangementProjectListener and ArrangementMixerSynchronizer with Electron @blue/data and Rust. Exercise simple instrument output, a missing strip and an unmatched strip with an effect and explicit destination. Compare authored XML, pre/post structure, both CSD profiles, active outputs and the second save. Distinguish diagnostics from silent loss. Preserve inactive channels and document whether further changes need review.

## UI scope

No visible change. Read-only compatibility analysis and regression tests for parsing, canonical reload and compilation. No automatic migration of user-authored Mixer data.

## Constitution and license review

Original Blue work under the existing project terms. No third-party source or assets incorporated. No new runtime, build or packaging dependencies, Node requirement, helper expansion or native service. Preserve the release default, project XML, history and execution permissions.

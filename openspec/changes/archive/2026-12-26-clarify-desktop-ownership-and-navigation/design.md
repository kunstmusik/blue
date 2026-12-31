## Context

Phase 236. Panel lifecycle wiring in the Workbench, string-based dispatch and scattered verification records make future changes harder to check.

## Decisions

Extract one focused construction and subscription seam and test its lifecycle. Prefer an existing typed projection over class suffixes where that eliminates a real dispatch risk without changing XML or WASM. Measure incremental engine, settings and UI edits with unchanged dependencies and identify linking and test coupling before considering a crate extraction. Improve navigation for feature owners without erasing historical evidence. Avoid speculative rewrites.

## UI scope

No visible change. Internal panel registration, typed desktop decisions, build measurements and navigation. Preserve existing appearance, layout, interactions and public contracts.

## Constitution and license review

Original Blue work under the existing project terms. No third-party source or assets incorporated. No new runtime, build or packaging dependencies, Node requirement, helper expansion or native service. Preserve the release default, project XML, history and execution permissions.

## Context

[Phase 330](../../../specs/rust-development/evidence.md#phase-330-desktop-library-boundaries) isolated a planner with few dependencies. Project history and metering exercise two larger state machines with different consumers, shared model dependencies and test-only entry points.

## Goals and non-goals

Determine what a GPUI-free test loop costs contributors when they return to the desktop. Keep the experiment in a disposable archive export. Do not convert the app to a library, create a production package or change CI.

## Decisions

- Keep the desktop package and binary identities, toolchain, profiles and normal linked build. In the trial only, make the desktop and unpublished `blue-session-trial` the default workspace members. Re-export the original modules at their existing paths. Compare full and ignored test names across all executables. A binary-only test filter misses moved tests.
- Move `apps/blue/src/history.rs` and its retention module together. Keep the document, inverse replay, savepoint identity and reset checks with ProjectHistory. Desktop project sessions still coordinate publication, editor drafts and Player reconciliation.
- Move `apps/blue/src/engine/meter.rs` including bounded decoding, per-pass observations, invalidation and peak handling. Keep the host packet types. Player still owns playback, cancellation and process retirement. Playback snapshots provide layout and identity. GPUI still schedules observations and draws meters. Moving the whole engine would also pull these desktop dependencies across the boundary.
- Count widened visibility, fixture adjustments and test hooks. Keep test support in the app's development dependency and library tests. Check the isolated dependency tree for GPUI and account for feature unification in full desktop builds.
- Measure both configurations at the same revision on one machine, with fresh target directories and matching job counts. Record clean and warm app builds, linked test sizes, warmed focused cases, equivalent meter and unrelated zoom edits and their reversals, subsequent test and app links, and full verification. Distinguish local observations from repeatable speed claims.

## Risks and recovery

Feature selection or missing tests can produce misleading savings. Reconcile discovery and verify both configurations before drawing conclusions. Report failed checks and measurement limitations. Discard the trial export after recording results. No production migration or rollback is required.

## UI scope

No visible change. The experiment relocates existing Rust modules only in a disposable copy and leaves every view and interaction in the desktop.

## Constitution and license review

Original Blue code stays within the GPL-3.0-or-later desktop scope. The disposable library uses existing blue-data, blue-host and serde_json dependencies. No new third-party material, runtime, build or packaging dependencies, Node requirements, helper responsibilities, native services or changes to shipped notices and inventories. Existing model, host and playback ownership and grants remain intact.

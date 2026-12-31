# Design

## Context

Phase 367 applies the existing substantial-suite requirement and Phase 273.5 discovery checks. The desktop owners are project/session, workbench/files/examples, engine/server and file_dialog. The host owners are engine/unix/mixer/routing and engine/unix/clips.

## Goals / Non-Goals

Keep all six test namespaces and their ordinary and ignored cases intact. Leave production boundaries, test hooks, feature flags and build timing alone. Keep the host module rename separate.

## Decisions

- Replace only the final inline test body in each owner with an ordinary private module declaration under its existing test condition. Each neighboring tests.rs retains shared fixtures and test helpers under the original parent. Extra nested modules would change the test filters.
- Adjust each relative fixture path by one directory. Compare the resolved original and extracted targets. Leave manifest-relative lookups and embedded strings intact.
- Keep the dialog source scanner unchanged. Its existing tests.rs exclusion covers this move. Keep the multiline sample with its apparent module declarations inside the string. Verify detection after test items and absence of production violations. Preserve the production rfd path on macOS.

## Risks / Trade-offs

Formatting and path changes can silently alter test inputs. Compare pre/post discovery and ignored lists on matching targets and features, check CI filters and run focused suites. Retain explicit opt-in for real engines.

## UI scope

No visible change. Test files move without changing UI code or native picker selection.

## Constitution and license review

Rechecked the constitution and Rust ownership guidance. Existing GPL-3.0-or-later tests stay in their original desktop and host packages with the same fixtures. No new material, runtime, build or packaging dependencies, notice or distribution changes.

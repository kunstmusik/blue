# Design

## Context

The two projects have different compiler pins, lockfiles and profiles. Cargo chooses its toolchain before reading a manifest path. The existing mixed-installation wrapper and comprehensive checks use Node.

## Goals and scope

Provide a small local loop for native check, build and ordinary tests from either a checkout or a clean export. Leave host grants, application launch, cross compilation, packaging, dependency acquisition and full verification with their current owners.

## Decisions

- Compile one standard-library source directly with rustc into `rust/target`. Locate the tree from the executable and read only the selected workspace's exact release pin at runtime. A root Cargo alias cannot choose a compiler before Cargo starts, and a third Cargo project would need another manifest and lock.
- Resolve the installed toolchain with rustup without installation, check both binaries and use its compiler explicitly. Use a fixed command vocabulary, the workspace directory, frozen Cargo, a local target and optional literal test filter. Refuse unsupported compiler and target configuration. Exit unsuccessfully on any setup or child failure.
- Keep the macOS checkout-denial harness. Add a separate launcher rehearsal using both real graphs, with named tests checked for execution. Retain the original full mode and its supplied engine, bindings and packaging checks. Unit tests cover argument and pin validation. A small export can exercise failure and working-directory cases without the full build.

## Trade-offs

This narrower path needs rustup, preinstalled releases and provisioned caches. The caller recompiles the launcher after source changes. Existing commands remain available for custom Cargo installations, component checks and release jobs. The launcher uses standard native paths and subprocesses on all three platforms. Validate Windows and Linux separately from macOS.

## UI scope

No visible change. Only developer build and test commands change.

## Constitution and license review

Original GPL-3.0-or-later development tooling under `rust/` and `scripts/` follows LICENSING.md and Principle VI. No new runtime, build or packaging dependencies, Node requirements, helper services, third-party material, shipped files or notice changes. The trial uses already supported rustup and Rust tools. Existing independent Cargo inventories and live comparison paths stay intact.

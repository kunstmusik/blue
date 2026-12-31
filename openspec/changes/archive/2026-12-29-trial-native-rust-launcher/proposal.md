# Trial native Rust build commands

## Why

A developer at the source root can accidentally build the desktop or portable model with the shell's compiler. Phase 346 trials a single offline entry point using each project's installed Rust release without Node.

## What Changes

- Offer focused native checks, builds and tests in a checkout or a provisioned source export.
- Verify pins and preserve separate Cargo graphs and targets. Retain existing full verification, live comparisons, WASM, documentation and release tooling.

## Capabilities

The trial implements the existing independent builds and reproducible tools requirements in `rust-development`. No requirement changes.

## Impact

The developer launcher, its tests and guide live in `rust/`. Original development tooling stays in the repository's GPL-3.0-or-later scope. No application, dependency graph or package changes.

# Rust Development Specification

## Purpose

Keep the [Rust workflow](../../../rust/README.md#development-loop) reproducible for the portable model and GPUI. Track [measured development costs](evidence.md) separately from correctness and [real project compatibility](../project-xml/evidence.md#bundled-project-inventory).

## Requirements

### Requirement: Rust-first development and maintenance

New application work SHALL target the Rust document and GPUI app. Existing Electron release paths and the live TypeScript comparison package MUST remain available during migration. Current behavior, outstanding changes and completed decisions SHALL be recorded in OpenSpec.

#### Scenario: Unsupported legacy project

- **WHEN** a project cannot be opened by Rust
- **THEN** the user can reopen the original in the existing application and contributors can reproduce the gap without changing a release default

### Requirement: Independent build and verification paths

Portable checks MUST run without a desktop build, engine or audio device. Full verification MUST retain live comparisons for native Rust, Node WASM and Chromium WASM. The GPUI job SHALL build the locked app independently and run its headless tests. Speed collection and audible checks MUST remain explicit.

#### Scenario: Portable verification

- **WHEN** CI runs the full Rust suite
- **THEN** the portable and host comparisons run even if the desktop toolchain is unavailable

#### Scenario: Desktop change

- **WHEN** a contributor runs the desktop job
- **THEN** Cargo checks formatting, tests, Clippy and the executable without starting audio

### Requirement: Read-only project inventory

The scan MUST compare both licensed example trees without rewriting files or executing guest code. It SHALL report original and normalized acceptance separately, verify TypeScript reload and history copy stability, compare native and Node WASM outcomes and fail on any rejection or lost coverage. Full verification MUST also compare Chromium WASM diagnostics, saves and reloads.

#### Scenario: Repeated source

- **WHEN** several example paths contain identical bytes
- **THEN** all paths appear in the inventory and the unique count includes the content once

#### Scenario: New failure

- **WHEN** either original or normalized XML fails an import, cross-read or stability check
- **THEN** verification fails and identifies the input

#### Scenario: Existing gap resolved

- **WHEN** a rejected project becomes loadable
- **THEN** native and WASM saves and reloads must agree before the success is counted

#### Scenario: Generated identities

- **WHEN** separate TypeScript loads allocate different absent IDs
- **THEN** comparison may align only those generated attributes and MUST preserve authored IDs, relationships and all other canonical content

### Requirement: Reproducible development handoff

Contributors SHALL be able to locate current Rust ownership, planned capabilities, validation commands, review responsibilities and licensing requirements from the checkout alone. A change with tasks MUST identify executable checks, license review, review of the integrated result and durable evidence. Visible ports MUST identify the Electron implementation and matched capture checks.

#### Scenario: A new desktop change

- **WHEN** a visible port lacks its reference, verification command or comparison task
- **THEN** the delivery check identifies the missing information before archival

#### Scenario: Unfinished acceptance

- **WHEN** a change still has incomplete acceptance work
- **THEN** the change can remain active but cannot pass the archive checks

### Requirement: Rust dependency and notice verification

Both locked Cargo graphs MUST have independently reproducible inventories. Verification SHALL flag changes and unidentified licenses for review. Desktop notice verification MUST check staged content against the maintained sources.

#### Scenario: Changed dependency

- **WHEN** a package, version, source or declared license changes in one graph
- **THEN** verification identifies the difference and leaves the checked-in inventory unchanged

#### Scenario: Damaged notice

- **WHEN** a required notice in the staged desktop bundle is missing or changed
- **THEN** verification fails and identifies that notice

### Requirement: Rust implementation review

The project MUST provide review guidance for native errors and history boundaries, ordinary module resolution, semantic styling, render ownership, background publication, gesture cancellation and foreign callbacks. Changes SHALL identify sensitive boundaries and verify their failure paths.

#### Scenario: A new editor

- **WHEN** contributors implement a durable gesture in GPUI
- **THEN** the scoped guidance identifies the command, cancellation, scale, render and review checks they need to cover

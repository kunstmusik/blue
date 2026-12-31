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

### Requirement: Standalone Rust source verification

A clean source export without Electron packages, workspace JavaScript dependencies or checkout links SHALL support locked builds, ordinary portable and headless desktop tests, WASM bindings and macOS staging with a supplied engine. The full checkout MUST retain the live reference suites and Electron release defaults.

#### Scenario: Clean source rehearsal

- **WHEN** a maintainer uses the documented export with fresh targets and provisioned tools
- **THEN** the libraries, blue-host, WASM bindings and GPUI build, ordinary tests pass and the staged app contains the supplied engine, expected icon and verified notices

#### Scenario: Missing export input

- **WHEN** the export lacks a required Rust fixture or the supplied engine is absent at staging
- **THEN** the affected step names the missing input and fails without borrowing files or artifacts from another checkout

#### Scenario: Live comparison coverage

- **WHEN** full verification runs in the complete checkout
- **THEN** the native, Node WASM and Chromium WASM comparisons, project inventory, per-project generation manifest, JS adapter and host comparisons remain enabled

### Requirement: Reproducible workspace tools

Each Rust workspace SHALL select documented compiler and component versions consistently in CI, local commands and wrapper scripts. A mismatched tool or target MUST produce an actionable diagnostic before a misleading result is reported.

#### Scenario: Competing Cargo installations

- **WHEN** a contributor's shell resolves Homebrew Cargo before rustup
- **THEN** verification either runs the workspace’s selected versions or reports the mismatch and recovery without changing the global default

#### Scenario: Desktop checks without the portable comparison suite

- **WHEN** a contributor runs the documented desktop verification entry point
- **THEN** it runs the same locked tests, format, Clippy and feature build checks as desktop CI without requiring the live TypeScript build

### Requirement: Standalone optional Java distribution

The Java helper SHALL build a jar with its matching Python library independently of Electron. The desktop and test hosts MUST preserve explicit runtime selection. Projects with scripts MUST remain loadable and safely savable without granting execution.

#### Scenario: Packaged resources

- **WHEN** the helper is staged for Electron or supplied for opt-in Rust tests
- **THEN** the same distribution provides the jar and complete adjacent library and resource verification identifies missing, unexpected or altered inputs

#### Scenario: No runtime grant

- **WHEN** a user opens and saves a supported scripted project without a configured helper
- **THEN** the script data survives reload and no helper runs merely because a test artifact is installed

### Requirement: Evidence for changing edit ownership

Contributors SHALL have scoped guidance for domain calculations, validated publication, draft recovery, projection dependencies and private inverse payloads. Proposals to share history values MUST include a controlled comparison with the existing representation and verify observable behavior independent of speed measurements.

#### Scenario: Compare effect representations

- **WHEN** the effects experiment is evaluated
- **THEN** maintainers can reproduce both variants on identical inputs, distinguish first-write and batch costs from replay and retained memory, and see a decision to retain, refine or revert with its supporting evidence

#### Scenario: Preserve earlier states and competing edits

- **WHEN** an edit fails validation, a frame loses its target or history branches after undo
- **THEN** ordinary tests verify immutable prior states, valid draft recovery, stable identities, revisions, saved state and linear replay authority across the affected boundaries

#### Scenario: Projection dependencies

- **WHEN** a linked Mixer gate changes a Score header while unrelated meter values also change
- **THEN** ordinary tests verify the required Score update and that meter readings themselves create no project history or Score reconstruction

### Requirement: Desktop Node dependency boundary

Rust and GPUI designs MUST disclose new runtime, build and packaging dependencies or state that there are none. New desktop features MUST use native services without adding Node.js requirements, TypeScript helpers or production imports from Electron packages. Unified Libraries and Blue Share MUST use the native host. The retired library helper has no standing exception. Any exception requires prior project-owner approval and a documented scope, rationale and removal plan.

#### Scenario: Reuse of the library helper

- **WHEN** a feature proposes restoring the library helper or adding a Node service behind an existing process
- **THEN** the reviewer treats it as a new dependency even with no new executable and requires a native implementation or an approved exception

#### Scenario: Existing compatibility paths

- **WHEN** a change adds cases to the live TypeScript, Node WASM or browser comparison suites
- **THEN** it can use the existing tools without an exception if it adds no Node requirement or helper responsibility

#### Scenario: Indirect packaging dependency

- **WHEN** a proposed desktop build step requires Node to generate a shipped asset
- **THEN** the design records the new Node requirement and explicit project-owner approval before implementation, even if the installed application never launches Node

### Requirement: Bounded desktop host failures

The desktop SHALL bound helper failure handling and preserve control of pending writes.

#### Scenario: Unknown write outcome

- **WHEN** a helper fails during a mutation
- **THEN** the caller reconciles without replay and raw output stays private

#### Scenario: Review a desktop extension

- **WHEN** production code adds a new helper responsibility or Node build step
- **THEN** the dependency audit flags it without blocking existing comparison tooling

#### Scenario: Retire a broken queue

- **WHEN** a lock is poisoned while the layout writer waits
- **THEN** shutdown can wake and retire the writer

### Requirement: Cross-platform service selection

For a new or materially changed native desktop service, the design MUST compare maintained cross-platform options and document macOS, Linux and Windows behavior and verification. Direct platform bindings MUST have a technical justification beyond dependency count and a narrow owner for resource lifetime and failure handling.

#### Scenario: A platform binding is necessary

- **WHEN** a shared API cannot provide a required native behavior
- **THEN** the design explains the gap, identifies the adapter and its cleanup rules, and records each other platform's equivalent, fallback or explicit limitation and follow-up check

#### Scenario: A portable library has different backends

- **WHEN** a service builds on multiple systems but has only been exercised on one
- **THEN** the evidence distinguishes build results from verified behavior and lists untested devices and workflows on the remaining systems

### Requirement: Repeatable desktop migration assessment

Blue SHALL report the Electron inventory by workflow and dimension alongside individual project outcomes and platform qualification before considering release changes.

#### Scenario: Partial evidence

- **WHEN** a workflow lacks an applicable verification
- **THEN** the assessment keeps the missing evidence visible

#### Scenario: Release decision

- **WHEN** a phase closes with open workflows
- **THEN** release defaults remain unchanged pending a separate decision

### Requirement: Validated Electron parity inventory

Blue SHALL track Electron workflow and bundled project compatibility with evidence and explicit outcomes.

#### Scenario: Continuous workflow validation

- **WHEN** Rust CI checks the parity inventory
- **THEN** malformed dispositions, broken local links, absent Verified evidence and missing required reasons or follow-ups fail independently of documented gaps

#### Scenario: Per-project audit

- **WHEN** compatibility is reassessed
- **THEN** evidence records original and canonical XML, host-free profiles, reviewed host generation and desktop compile, playback and offline audio independently, with a named next check for unresolved cases

### Requirement: Native Unified Library storage backend

`blue-host` SHALL provide an optional `unified-library` feature that implements Unified Library SQLite storage, schema v1/v2 migrations, cross-process `.startup.sqlite` and `.lease.sqlite` locking, `blue-libraries-state.json` persistence, recovery, payload classification, legacy Java XML import/export, and automatic `~/.blue` migration natively in Rust without requiring Node.js or `packages/blue-app`. GPUI's user-profile Libraries and Exchange/Recovery workers MUST use the native backend.

#### Scenario: Shared SQLite profile interoperability

- **WHEN** Electron creates and mutates a disposable `blue_libraries.sqlite` profile and native Rust opens, edits, and closes the same profile (and vice versa)
- **THEN** both applications agree on schema version, `content_revision`, node metadata, `search_name`, raw XML payloads, and payload hashes without data loss

#### Scenario: Concurrent recovery refusal and rollback

- **WHEN** recovery is requested while another client holds the library lifetime lease
- **THEN** native recovery fails closed without disturbing the active database or its companion files

#### Scenario: Native GPUI Libraries panel without Node.js

- **WHEN** the GPUI Libraries panel opens a disposable native profile without `BLUE_LIBRARY_NODE` or `BLUE_LIBRARY_HELPER`
- **THEN** browsing, editing, import/export, and recovery succeed without launching a Node.js subprocess

### Requirement: Native Blue Share client without Node.js helper

`blue-host` under the `unified-library` feature SHALL implement Blue Share natively in Rust using `ureq` with `rustls`. It MUST enforce host-only cookies, no redirects, a 16 MiB response cap, a 30-second timeout, allowlisted error projection, XML publish validation, `410` removal, `401` expiry, and reconciliation fencing across dialog close/reopen. Production builds SHALL target only `https://blue.kunstmusik.com`, and loopback overrides SHALL accept only `http://127.0.0.1:<port>`.

#### Scenario: Full Blue Share browse, import, publish, and remove against loopback server

- **WHEN** a `blue_host::libraries::Client` configured with a loopback `http://127.0.0.1:<port>` origin browses categories/resources, imports an item into SQLite, signs in, prepares and publishes a library item, lists submissions, removes an item, and signs out
- **THEN** all operations succeed with exact cookie isolation, revision checks, and SQLite state updates without launching Node.js

#### Scenario: Strict error, redirect, cookie, and reconciliation enforcement

- **WHEN** the server returns 302 redirects, `Domain=` or HTTP `Secure` cookies, 401 expiry, 403 `TERMS_NOT_ACCEPTED`, 410 `RESOURCE_REMOVED`, invalid publish XML, stale source revisions, or a dropped publish/remove response
- **THEN** the client refuses redirects and invalid cookies, projects only fixed error wording, expires sessions on 401, treats 410 removal as confirmed absence, and fences subsequent writes until `mine` reconciliation completes

### Requirement: Zero desktop Node.js helper coupling

The GPUI desktop application in `apps/blue` and `blue-host` SHALL have no temporary `native` module/API indirection, no `Runtime`/`Backend` helper layers, and no dependency on `rust/libraries/`, `apps/blue/library-bundle.sh`, Node.js, or `packages/blue-app`.

#### Scenario: Desktop dependency check enforces zero helper sites

- **WHEN** `node scripts/check-desktop-dependencies.mjs` and its test suite run
- **THEN** they inspect the desktop in `apps/blue`, pass with zero reviewed helper sites in desktop production code and confirm `rust/libraries/` and `library-bundle.sh` are absent

### Requirement: Canonical Rust desktop design

The Rust desktop SHALL own the Blue design system. Changes SHALL compare against Electron, follow the documented typography roles, component geometry and interaction states, and explain intentional differences.

#### Scenario: Application text and controls

- **WHEN** changing an application-owned panel
- **THEN** contributors consult DESIGN.md and docs/typography.md, use the applicable roles and check layout, states and scaling against matched Electron views

#### Scenario: Project-authored interface

- **WHEN** a control has authored typography or nested group bounds
- **THEN** the design review preserves those choices and checks painting and hit testing independently of application defaults

### Requirement: Downloadable native Blue desktop test builds

Rust test builds SHALL verify the staged native application and distribute directly downloadable testing packages in read-only workflows. Test workflows SHALL NOT publish a release or consume signing credentials.

#### Scenario: Test a revision

- **WHEN** a pull request or development push runs on supported targets
- **THEN** the matching checks run and each successfully verified target exposes its versioned test installers

#### Scenario: Incomplete payload

- **WHEN** a required asset, validated engine or runtime library is absent
- **THEN** packaging fails before uploading the affected installer

#### Scenario: Resolve test assets

- **WHEN** the installed desktop opens with the packaged resources
- **THEN** the application resolves the sibling engine, runtime library and manual independently of the checkout

### Requirement: Digest-matched project evidence

Blue SHALL reject mismatched project evidence before publishing refreshed coverage.

#### Scenario: Changed bytes

- **WHEN** a known path has new content
- **THEN** prior host results cannot qualify the new digest

#### Scenario: Missing observation

- **WHEN** a runtime stage has no matching evidence
- **THEN** it stays unrun with its next check recorded

### Requirement: Windows desktop and loopback verification

Windows verification SHALL run the headless desktop checks and require actual execution of both authenticated Rust loopback integration cases in the real-engine job.

#### Scenario: Skipped loopback check

- **WHEN** no tests match a filter or an expected case is ignored
- **THEN** the job fails even if the Cargo process exits successfully

#### Scenario: Desktop coverage

- **WHEN** the Windows job runs
- **THEN** it retains the smoke checks, checks both lint modes and records headless suite counts

### Requirement: Desktop ownership and build evidence

The desktop SHALL keep a single owner for the extracted panel path and document measured build and verification boundaries before splitting a crate.

#### Scenario: Panel lifecycle

- **WHEN** the panel is opened, floated, revealed or released
- **THEN** one instance owns subscriptions and receives events while live

#### Scenario: Dispatch

- **WHEN** a retained or nested object appears
- **THEN** the desktop chooses the correct behavior without changing authored content or the wire format

### Requirement: Verify installed native desktop workflows

Desktop test packaging SHALL distinguish staging, executable startup and installed runtime checks. The delivered binary SHALL independently check its release metadata and local resources, exercise project persistence and verify rejection of an incompatible engine report. Checks SHALL use disposable isolated profiles, fixed inputs and no device, network, user project or script access.

#### Scenario: Verify a delivered application

- **WHEN** CI checks a mounted, installed or extracted desktop package
- **THEN** the packaged executable confirms its version and required resources and saves a modified copy of a fixed project that reopens with the change while the original remains unchanged
- **AND** any missing required asset, unexpected result or timeout fails the check

#### Scenario: Reject an incompatible engine report

- **WHEN** the packaged executable loads the controlled project and receives a report with an incompatible protocol
- **THEN** the production decoder rejects that protocol specifically and the same project remains editable and can be saved and reopened

### Requirement: Keep substantial Rust tests beside their owners

Blue SHALL organize substantial Rust suites in neighboring test modules and keep their shared inputs local to the behavior that owns them. A small focused test MAY remain inline. Moving tests MUST preserve their coverage and account for name changes, filters, ignored cases and relative fixture paths.

#### Scenario: Reorganize the desktop engine suites

- **WHEN** the live Mixer and launcher suites are moved into sibling test modules
- **THEN** the discovered ordinary and ignored tests and the filters used by verification commands remain accounted for
- **AND** runtime visibility and playback behavior stay unchanged

#### Scenario: Simultaneous test captures

- **WHEN** more than one silent engine test allocates a capture directory
- **THEN** each owns a distinct new directory and leaves any existing path alone

### Requirement: Reproducible Rust verification costs

Contributor guidance SHALL distinguish focused, component, full integration and release checks. Faster local feedback MUST preserve all applicable integration and packaging checks. Verification cost comparisons SHALL identify the workload, revision, environment, cache state, coverage and outcomes. Timing collection MUST remain opt-in.

#### Scenario: Iterate on a desktop change

- **WHEN** a contributor runs one filtered desktop test during development
- **THEN** the guidance explains how to confirm the intended test ran and which full checks apply before integration

#### Scenario: Evaluate a verification change

- **WHEN** maintainers compare local builds and existing CI runs
- **THEN** they can distinguish clean, unchanged and edited builds, storage use, elapsed time and summed runner time
- **AND** failed or missing observations remain visible and timing alone cannot establish equivalent coverage

### Requirement: Migration evidence reconciliation

Blue SHALL publish a traceable candidate assessment without selecting a release.

#### Scenario: Evidence gap

- **WHEN** an applicable check is missing or simulated only
- **THEN** the report names the remaining check, priority and consequence for release

#### Scenario: Rollback

- **WHEN** a return to Electron is evaluated
- **THEN** verified recovery steps and unsupported cases are listed separately

### Requirement: Rust desktop audio verification in branch CI

The desktop push and pull request workflows SHALL request read-only checks, test installers and silent native audio verification independently on develop, main and codex/rust-gpui. Audio verification SHALL exercise the Rust host on Windows, macOS and Linux against the built engine and stock Csound, keeping reference coverage and independent manual reruns available.

#### Scenario: An audio regression on a desktop branch

- **WHEN** either named Rust playback or Clips loopback case fails, is filtered out or is skipped on a target
- **THEN** the audio job on that target fails and other targets and test installers can still run

#### Scenario: An isolated audio rerun

- **WHEN** a contributor requests just the acoustic workflow
- **THEN** the same audio matrix runs without triggering installer builds or publishing a release

### Requirement: Matched desktop visual acceptance

A desktop comparison SHALL identify both source revisions, the populated case, logical sizes, zoom, scale and capture methods. The report MUST reject incomplete or mismatched pairs and record intentional differences.

#### Scenario: Inspect populated project metadata

- **WHEN** the reviewer captures Project Properties at normal and constrained sizes
- **THEN** the report pairs the Title, Author, long Notes and advanced settings views with the same historical fixture

#### Scenario: A frame is missing

- **WHEN** a required view or geometry is missing or inconsistent
- **THEN** verification fails without claiming a matched comparison

### Requirement: Candidate upgrade and recovery evidence

Candidate qualification SHALL separate exercised upgrade and rollback paths from simulations and from untested system or account changes.

#### Scenario: Reopen a preserved project

- **WHEN** an older package is reopened after a candidate save in a disposable profile
- **THEN** check the expected settings, referenced media and project state and record which recovery path was exercised

#### Scenario: Rollback needs further access

- **WHEN** a system installation or separate account cannot be exercised safely
- **THEN** preserve that platform gap explicitly without using a real profile

### Requirement: Installed desktop candidate assessment

A candidate assessment SHALL distinguish evidence for the exact build from later source checks, historical comparisons and pending manual steps.

#### Scenario: Reconcile candidate evidence

- **WHEN** the installed desktop is assessed for release
- **THEN** record blockers and separate enhancements, retaining incomplete work and making no release or archival decision for the historical application

### Requirement: Apple silicon desktop check scheduling

An ordinary develop push SHALL request one Apple silicon job each for GPUI including host MIDI, test packaging and stock Csound. The historical reference workspace MAY run separately. Other platforms SHALL retain independent host checks.

#### Scenario: Native host and desktop MIDI coverage

- **WHEN** a Mac desktop verification runs
- **THEN** it checks the portable dependency boundary, tests the physical MIDI adapter without hardware and verifies desktop MIDI routing and the full app

### Requirement: Desktop macOS runner recovery

Blue SHALL report macOS queue and execution durations, cancellations and acquisition misses separately. Automated retries SHALL require a completed desktop failure with only confirmed unassigned macOS acquisition cancellations, a fresh attempt check after a delay and at most two retries. Write permission MUST stay separate from build jobs.

#### Scenario: No hosted Mac is assigned

- **WHEN** GitHub records an acquisition failure for a cancelled Apple silicon job with no runner or steps
- **THEN** a current eligible failure can retry after backoff without rerunning successful jobs or changing the commit

#### Scenario: Recovery would repeat unrelated work

- **WHEN** a job has run and failed, a cancellation is unexplained, the run is stale or the budget is exhausted
- **THEN** the listener reports the outcome without requesting another attempt

#### Scenario: GitHub repeats old job records

- **WHEN** a retry carries over an earlier success
- **THEN** runner and queue totals count the original execution only once

### Requirement: Rust desktop beta delivery

Blue SHALL derive Rust desktop beta releases from the desktop Cargo version and a matching immutable beta tag, using distinct beta and tester installations. Only the release environment MAY publish after verifying all packages, revision, manifest and SHA-256 checksums.

#### Scenario: Rehearsal

- **WHEN** a maintainer runs the release workflow manually on develop
- **THEN** it verifies four native packages and release metadata without creating or publishing a release

#### Scenario: Approved beta

- **WHEN** a matching new beta tag passes qualification
- **THEN** the publisher verifies and publishes the macOS arm64 DMG, Windows x64 EXE, Linux x64 DEB and AppImage, checksums and manifest as a GitHub prerelease

#### Scenario: Publication refusal

- **WHEN** the version disagrees, a release already exists or the assets fail validation
- **THEN** the workflow refuses publication and preserves existing releases

## ADDED Requirements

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

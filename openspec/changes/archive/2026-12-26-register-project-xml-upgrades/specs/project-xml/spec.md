## ADDED Requirements

### Requirement: Ordered project format upgrades

The portable loader SHALL select each strictly newer upgrade exactly once in increasing target-version order from the original source version. It MUST finish applicable raw structural migrations before hydration. The project writer and Csound importer SHALL use the same explicit project format version, independent of runtime and CSD generator versions.

#### Scenario: Before a release boundary

- **WHEN** a missing, short, beta, development or release version is read
- **THEN** missing components are zero, a preview precedes the corresponding release, and the 2.1.10 and 2.3.0 upgrades run only for applicable inputs.

#### Scenario: Modern project with an older subtree

- **WHEN** project timing, legacy Audio Layers or panning need graph normalization in a current file
- **THEN** the shape-based migration still runs. Shared class migrations also work on standalone resources without requiring a project version.

#### Scenario: Save or reject after multiple steps

- **WHEN** a migration succeeds or a later step conflicts
- **THEN** a successful save emits the current project version and is stable on reload. A rejected replacement preserves the active project and reports its original source location.

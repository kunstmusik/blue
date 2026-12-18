# Project XML Specification

## Purpose

Read and save supported Blue projects and standalone items with one host-neutral Rust model shared by native and WASM callers. The [compatibility evidence](evidence.md) defines the supported forms and migration owners.

## Requirements

### Requirement: Atomic document replacement

The caller-owned document MUST start empty and publish only a fully validated candidate. The reader SHALL index original paths before migration and reject DTDs, namespaces, excessive nesting, unknown shapes and conflicting values. Diagnostics MUST identify the source, severity, code, path, message and recovery, with member and value where applicable and parser coordinates for syntax errors.

#### Scenario: Failure following a migration warning

- **WHEN** a replacement produces a warning and then fails validation
- **THEN** diagnostics retain original locations, earlier XML remains available for recovery, and all document compilation stays blocked until a successful replacement.

### Requirement: Canonical project round trips

The reader MUST migrate project structure on the raw tree before hydration. The typed writer SHALL preserve significant text, metadata, identities and reference relationships, emit canonical names and return detached XML. Missing parameter IDs MUST use the caller's fresh namespace and collisions MUST fail.

#### Scenario: Sparse project with omitted mixer

- **WHEN** the caller loads the [sine example](../../../skills/blue-projects/assets/example.blue)
- **THEN** the default disabled mixer receives distinct parameter IDs in Volume, Pan, Width, Dual Left, Dual Right order, and reopening the save preserves those IDs and produces byte-identical XML.

#### Scenario: Historical object references

- **WHEN** a sound-object library item lacks an ID and nested instances use its original index
- **THEN** the loader assigns a free ID and remaps those references, rejecting unresolved references or cycles.

### Requirement: Standalone resources

A standalone call MUST accept one supported instrument, effect, sound object, UDO, preset or preset group with its source label and origin. It SHALL use the same class-local migrations as project loading, independent of project version. Hosts supply the XML. Readers MUST keep code inert and perform no file or network access.

#### Scenario: Conflicting opcode signatures

- **WHEN** a disk, library or BlueShare item contains conflicting nonempty signature forms
- **THEN** the reader reports the conflict with source attribution and returns no resource.

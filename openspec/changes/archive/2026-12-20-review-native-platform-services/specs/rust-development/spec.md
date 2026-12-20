## ADDED Requirements

### Requirement: Cross-platform service selection

For a new or materially changed native desktop service, the design MUST compare maintained cross-platform options and document macOS, Linux and Windows behavior and verification. Direct platform bindings MUST have a technical justification beyond dependency count and a narrow owner for resource lifetime and failure handling.

#### Scenario: A platform binding is necessary

- **WHEN** a shared API cannot provide a required native behavior
- **THEN** the design explains the gap, identifies the adapter and its cleanup rules, and records each other platform's equivalent, fallback or explicit limitation and follow-up check

#### Scenario: A portable library has different backends

- **WHEN** a service builds on multiple systems but has only been exercised on one
- **THEN** the evidence distinguishes build results from verified behavior and lists untested devices and workflows on the remaining systems

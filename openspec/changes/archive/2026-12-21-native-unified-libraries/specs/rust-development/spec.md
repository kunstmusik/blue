## ADDED Requirements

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

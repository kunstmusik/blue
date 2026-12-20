## ADDED Requirements

### Requirement: Shared user library persistence

The desktop SHALL use Electron’s Blue profile, SQLite schema and ordered migrations, including the one-time Java library migration and its state file.

#### Scenario: Share user content

- **WHEN** both hosts open the same profile and commit successive edits
- **THEN** the same item identities, revisions, payloads and root folders are visible after reopening

#### Scenario: Migrate once

- **WHEN** a legacy configuration is opened twice or two current hosts initialize concurrently
- **THEN** each eligible source is processed once and originals and unsupported payloads survive

#### Scenario: Refuse incompatible storage

- **WHEN** migration fails or the database uses an unknown newer version
- **THEN** the client reports failure and does not substitute an empty database or publish a partial schema

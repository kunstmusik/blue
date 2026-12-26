## ADDED Requirements

### Requirement: Desktop one-shot engine ownership

The desktop SHALL require its one-shot Blue Engine to verify and monitor its direct parent before running Csound. Owner loss MUST terminate that child independently of Csound progress. It MUST NOT authorize signaling any other process, publishing unfinished output or deleting files.

#### Scenario: Desktop disappears during performance

- **WHEN** a desktop owning standalone playback, fixed Score fallback, prepared Track stretching, a staged disk render or Freeze exits unexpectedly
- **THEN** the owned engine exits even if an inherited output receiver remains open

#### Scenario: Invalid or unsupported ownership

- **WHEN** the one-shot engine cannot verify its owner or rejects the required option
- **THEN** the request fails without an unmonitored retry

#### Scenario: Live owner

- **WHEN** Csound completes while the owning desktop remains alive
- **THEN** the engine preserves its normal result and the desktop retains publication and teardown authority

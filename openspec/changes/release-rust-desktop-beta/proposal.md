## Why

The owner approved integration of PR #825 and publication of Blue 3.0.0-beta.8 as the first Rust desktop prerelease. The existing tag pipeline still builds Electron. Rehearse the new path before issuing an immutable tag.

## What Changes

- Qualify develop and retire temporary branch rules. Keep per-commit installers.
- Stage distinct native beta installs, check distribution contents, validate release metadata against Cargo, and publish verified packages through the release environment.
- Exercise migration, rollback, installed application checks and release rehearsal. Document residual risks for testers.

## Capabilities

### New Capabilities

### Modified Capabilities

- `rust-development`: Define the Rust prerelease path alongside tester packages.

## Impact

Desktop package identity, workflows, validation, notices, release documentation and acceptance evidence change. No Electron archival, npm publication, project migration rule or device access change.

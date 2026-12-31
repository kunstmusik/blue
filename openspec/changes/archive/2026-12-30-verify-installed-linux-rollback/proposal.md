## Why

Phase 375 needs evidence from installed packages. The Linux recovery exercise currently assumes extracted AppImages and starts with modern library data.

## What Changes

- Verify replacement and downgrade of two published Debian packages under a private root.
- Extend the existing opt-in packaged workload to accept installed executables and verify automatic migration and rollback of an unsupported library item.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

None. Exercise existing library migration, project recovery and profile compatibility requirements.

## Impact

Only the Linux verification driver and maintainer evidence change. No installed application behavior, dependencies, project data or release workflows change.

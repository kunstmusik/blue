## Why

The main desktop lives at `apps/blue-gpui`. Using the product name for the source directory lets contributors find Blue under `apps/blue` while GPUI remains the desktop toolkit. Build, inspection and packaging tools must all agree on the path.

## What Changes

- Move the desktop tree to `apps/blue` and update workspace tooling, CI, staging, project guidance and active OpenSpec links in one commit.
- Keep the Cargo package, executable, application identifiers, user data paths, upgrade discovery, developer commands and independent toolchains stable.
- Keep numbered specs and archived records historical. Do not add a second source tree or a symlink.

## Capabilities

### Modified Capabilities

- `rust-development`: Require existing desktop dependency checks to guard the new source location.

## Impact

Local scripts that directly name the old checkout path will need to use the new one. The public app, project formats, licenses, runtime and tagged release process are unchanged.

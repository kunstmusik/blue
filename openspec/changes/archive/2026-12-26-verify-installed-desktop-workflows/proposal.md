## Why

Phase 230m needs runtime evidence from the delivered binary. A staged payload and successful launch probe cannot establish that an installed application finds its resources, reopens saved projects or survives an incompatible engine report.

## What Changes

- Add independent headless checks for package identity and resources, desktop project round-trip and engine mismatch followed by continued project use.
- Exercise delivered package layouts under disposable profiles before upload. Repeat on downloaded AppImages and their extracted launchers.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `rust-development` adds installed runtime checks alongside existing native test builds.

## Impact

GPUI startup dispatch, package verification and CI only. No new dependency, hardware, execution permission or release default.

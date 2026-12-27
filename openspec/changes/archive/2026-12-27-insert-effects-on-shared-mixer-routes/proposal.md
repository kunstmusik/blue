## Why

A shared pass with working Sends also needs a safe way to insert, move and bypass processors without interrupting a held Clip.

## What Changes

- Qualify the shared startup profile and preserve fallback before publication.
- Check the desktop and native startup decision and protect the installed graph across refusals.
- Exercise insert, motion, bypass, history and held audio on the silent backend.

## Capabilities

### Modified Capabilities

- `host-execution` — Insert effects on a shared Mixer route

## Impact

Existing Rust host-execution behavior, tests and delivery evidence. Keep XML, public project editing contracts and ordinary engine plans compatible.

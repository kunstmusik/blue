## Why

Shared Project Audio needs the authored time coordinates for live route curves. Reusing the ordinary pass transformation would apply tempo or start offset twice.

## What Changes

- Qualify the shared Score and Clips route projection independently of ordinary playback.
- Keep live input without a shared Writer and automated startup outside admission.

## Capabilities

### Modified Capabilities

- `csd-generation` — Project shared route automation in project beats

## Impact

Project beats must survive a nonzero render start and tempo change. Preserve the original compiled controls and their ownership. Preserve project XML, startup CSD, typed history and existing runtime grants.

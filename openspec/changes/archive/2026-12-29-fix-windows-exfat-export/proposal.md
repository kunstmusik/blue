## Why

The Phase 348 Windows Server 2022 exFAT test failed with error 87 reserving the parent directory of a new WAV. No renderer had run. An unsupported directory identity query must not prevent safe exports where equivalent checks are available.

## What Changes

Support verified local Windows exFAT directories at the offline export boundary. Recheck the original parent, staged audio and published file, including a competitor arriving during rendering. Preserve refusal when identity cannot be established.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Offline export on Windows exFAT volumes.

## Impact

Desktop offline publication, the Windows host adapter and tests. No change to project formats, permission grants or dependency inventories.

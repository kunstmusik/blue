## Why

Bring examples and existing Csound work into an editable Blue project while protecting original files. Allow deliberate reversion to the on-disk project.

## What Changes

- Support factory examples and import a CSD or a paired orchestra and score.
- Exercise cancellation, stale confirmations, relative media, failure to load, saving and reopening.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — File sources and project reversion.

## Impact

Open independent untitled drafts and retain the source directory for relative media. Stage only allowlisted examples and their assets with notices. Reject ambiguous orchestra extraction, unsafe expansions and unsupported numeric forms. Revert uses a fresh validated session and discards the prior history only on confirmation.

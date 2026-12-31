## Why

After a crash, temporary CSD files can outlive their render. Their ownership differs from a recoverable project or a user-authored CSD.

## What Changes

- Own legacy discovery, review and result reporting by folder and order it after recovery prompts.
- Use locked, identifiable Rust temporary snapshots for one-shot playback and offline renders. Check opt-out, changed files, normal teardown, competing sessions and interrupted work.
- Test bounded discovery, stale replies, links, changed identities, refused writes and partial outcomes on disposable files.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Review abandoned temporary Csound documents.

## Impact

The host creates transient files for one-shot runs and disk renders. The desktop owns recovery and cleanup prompts. No change to script grants, playback or project XML.

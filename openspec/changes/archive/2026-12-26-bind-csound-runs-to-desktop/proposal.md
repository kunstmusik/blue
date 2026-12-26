## Why

An abrupt desktop exit bypasses Player teardown. The one-shot engine returns before server owner monitoring begins, so playback or a render can continue.

## What Changes

Bind GPUI one-shot playback and staged audio renders to their launching process. Fail closed when parent verification fails and retire only the owned child. Preserve the unowned command line for independent clients.

## Capabilities

### New Capabilities

### Modified Capabilities

- `host-execution` — owner lifetime for one-shot Csound.

## Impact

GPUI command construction, the matching native engine and silent process tests. No project or protocol data changes.

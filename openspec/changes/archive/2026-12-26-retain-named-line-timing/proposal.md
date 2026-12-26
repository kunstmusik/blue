## Why

An ordinary LineObject has the same historical timing edge case as a Zak line. The maintained Electron writer can drop an explicitly unsupported mode and its repeat point on the next save. Rust rejects that input today.

## What Changes

Preserve the historical mode and authored repeat coordinate across both clients. Exercise placement, resource transfer, history and clipping. Resolve empty line names before collision checks and event generation. Do not infer timing semantics for other classes.

## Capabilities

### Modified Capabilities

- `project-xml` — Include named control lines in the explicit historical timing contract.

## Impact

Phase 227 changes the portable Score reader and the maintained TypeScript LineObject writer. It uses the existing imported value and leaves editing options, playback policy and release selection intact.

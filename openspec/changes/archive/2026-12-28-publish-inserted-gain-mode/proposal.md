## Why

A running gain processor needs a single confirmed decision when its automation line is removed or restored. Independent writes could expose a mismatched amount and mode for a whole audio block.

## What Changes

- Deliver a private mode change through the ordinary Score worker with the current opaque receipt.
- Publish amount and mode in one update, never retry an ambiguous change and preserve the previous writer on refusal.
- Measure the release ramp and restored elapsed curve on the existing processor.

## Capabilities

### Modified Capabilities

- `host-execution` — Deliver paired automation release and restoration.

## Impact

Rust serial host, scripted peers and opt-in null audio. No new protocol, saved format, public channel alias or desktop command.

## Why

Some desktop calculations have no UI dependencies, yet a focused test still builds and links the whole desktop binary.

## What Changes

Trial an internal render command planner library in a disposable export. Compare its resolved dependencies, focused tests and downstream test and binary rebuilds with the existing application. Repeat the baseline UI edit.

## Capabilities

No change to published requirements. Apply the Rust development verification contract.

## Impact

Preserve test counts and the separate portable workspace. Reject an extraction if its integration or maintenance cost outweighs the benefit for normal edits.

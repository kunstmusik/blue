## Why

A composer can change a running gain but cannot yet move its processing before or after a Send. A change in placement alone can change the mix while leaving every scalar and output route untouched.

## What Changes

- Preserve one or two confirmed control ports per installed processor across ordinary Score moves between Master Post and source Pre and within the source chain.
- Adopt the complete execution order, including Send offsets and disabled entries. Check for obsolete controls and unsafe destinations.

## Capabilities

### Modified Capabilities

- `host-execution` — Move a confirmed gain without redirecting controls or rebuilding the processor.

## Impact

Rust projection, routing validation, desktop delivery and tests. The existing host protocol and Mixer edit paths are retained. No file format, launch, packaging or user authorization change.

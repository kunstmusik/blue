## Why

Changes to the embedded BlueX7 program could leave an adaptation or dispatch substitution incomplete without failing the current digest comparison.

## What Changes

- Verify the source markers and ordered signature used to adapt the embedded voice.
- Assert generated dispatch, pitch envelope reads, release and output paths.

## Capabilities

### Modified Capabilities

- `csd-generation` — Embedded BlueX7 voice contract

## Impact

Check the existing BlueX7 transformation. Keep the embedded asset, attribution, digest and live TypeScript comparison unchanged.

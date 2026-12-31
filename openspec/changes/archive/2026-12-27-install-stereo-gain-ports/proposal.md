## Why

An effect controlling the left and right lanes separately needs two independent numeric ports. Treating one processor as two effects could split a single bypass gesture and consume extra rack space.

## What Changes

- Qualify an exact manual gain for each stereo lane in an installed Master Post processor.
- Prepare both values together and retain individual preview, commit and cancellation authority.
- Keep existing mono-control stereo gains, startup behavior and the native protocol.

## Capabilities

### Modified Capabilities

- `host-execution` — Install and change independent lane controls on a single processor.

## Impact

The Rust model, managed host and desktop worker share one ordered binding per lane. Project XML, release packaging, permissions and native protocol are unchanged.

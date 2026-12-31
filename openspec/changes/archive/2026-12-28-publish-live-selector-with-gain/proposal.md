## Why

Changing a file selector can affect a Csound expression even when no media is opened. The existing live numeric control path must distinguish a string-only edit from a no-op and must never apply just one part of a combined edit.

## What Changes

Qualify one stereo, enabled Master Pre processor with a manual gain and a selector comparison on an ordinary Score pass. Deliver both typed values using the existing native protocol, retain the previous audio on rejection and verify the actual sound across history.

## Capabilities

### Modified Capabilities

- `host-execution` — Deliver the selector and gain for the existing processor in one revision.

## Impact

Portable model, live control projection, Rust host, desktop queue, controlled XML and PCM evidence. No media permission, new dependency, UI control or protocol version.

## Why

A project may provide its own numeric M_PI in Global Orchestra. A live effect must use the value that the engine started with. A changed project definition is not proof of the running value.

## What Changes

Keep the existing closed stock gain and allow it to reference one exact numeric startup definition. Reject changes to that definition while the original pass continues. Preserve ordinary manual routes, Sends and Subchannels under their existing checks. Restrict processor admission to this constant gain.

## Capabilities

### Modified Capabilities

- `csd-generation` — Verify the source definition and pass ownership for an isolated constant.

## Impact

Portable startup and proposal checks, with silent native audio and desktop history tests. Existing native startup options and resolver. No distribution change.

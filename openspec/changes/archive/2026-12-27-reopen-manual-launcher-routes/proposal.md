## Why

An eligible shared stereo session can create a Subchannel and a Send live. Once saved, the same manual path can prevent dynamic routing on the next launch.

## What Changes

- Admit a saved manual source Send with one processor-free Subchannel to Master in a qualified shared session.
- Use the compiled channel and Send identities and keep newly created controls distinct.

## Capabilities

### Modified Capabilities

- `csd-generation` — Qualify saved manual routes on the shared launcher

## Impact

Compiled controls have their own writers. Reallocating them as new controls could change gain or misdirect a pending edit. Keep existing project XML, disk rendering, grants and editing history unchanged.

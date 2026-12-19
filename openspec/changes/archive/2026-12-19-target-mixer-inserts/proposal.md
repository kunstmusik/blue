# Target mixer inserts by document identity

## Why

Two effects with the same name can sit on opposite sides of a fader. An editor needs to keep its target when a neighbor moves, reject a stale command and restore the exact instance on undo.

## What Changes

- Give mixer chains a detached, ordered projection and document-local keys for inserts in `project/mixer` and the identity index. Keep sends and effects interleaved.
- Use revision-bound mixer patches to enable the mixer, toggle entries, move an entry within one channel and guard removal. Verify one-step history, branch safety, automation references and no-ops.
- Expose the same data and commands in `blue-data-wasm` and `rust/js`. Exercise the two Gain instances and a mixed chain against live TypeScript in `rust/parity`.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` adds Stable mixer inserts.

## Impact

Portable document, WASM bindings, JS API and desktop history dispatch. No routing, project schema, engine or library change.

## Why

Blue Live in GPUI triggers only GenericScore cells without note processors. Electron triggers every acyclic sound object. Preparation also runs on the UI thread, which is unsuitable for heavier generators and scripts.

## What Changes

- Trigger PatternObject, PianoRoll, JMask, Tracker, PolyObject, Instance and other cells that generate notes without a script, with their note processors.
- Trigger Python, JavaScript and Clojure cells when that runtime was already allowed for the project. A cell without permission is refused before any script starts.
- Prepare batches on a background worker with cancellation and discard stale results.
- Accept the note values and instrument targets that the powered session supports.

External cells stay refused, because GPUI has no runtime for them. Machine cells stay refused until Machines join shared sessions.

## Capabilities

### New Capabilities

- None.

### Modified Capabilities

- `project-editing`: Which cells prepare a batch and how scripts are authorized.
- `desktop-workbench`: Background preparation, cancellation and messages.

## Impact

- `rust/crates/blue-data/src/project/{auxiliary/trigger,score/render}.rs`, `rust/crates/blue-host/src/lib.rs`, `apps/blue-gpui/src/workbench/blue_live*` and tests
- `rust/parity/blue-live.mjs`
- No C++, XML or dependency change and no new permission.

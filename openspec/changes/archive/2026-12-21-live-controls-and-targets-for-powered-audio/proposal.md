## Why

Powered live-only Project Audio currently starts without live control or mixer-gate delivery, rejects enabled Track instruments, and omits named Orchestra assignments from its managed input target catalog. When a project's Score or Clips cannot join the shared scheduler, users should still be able to tweak BSB/mixer controls, toggle mute/solo gates, and play focused Track or named Orchestra instruments without restarting Project Audio.

## What changes

- Compile enabled Track instruments and advertise emitted numeric and named Orchestra targets plus Track targets in the live-only runtime orchestra.
- Bind a live-only `EnginePlan` with non-automated parameter channels and mixer gate bindings, ignoring unrelated timeline automation curves and tempo maps.
- Pass the live-only plan and gate catalog into `EngineSession::prepare_input_with_plan` and flush live control and gate writes alongside managed input in the powered launcher worker.
- Support pointer drag previews and live `Manual`, `Gates`, and `MixerSendAmount` reconciliation (commit/undo/redo) on powered live-only sessions without dropping held MIDI notes.
- Route Focused Target (Virtual Keyboard and physical MIDI) to numeric Orchestra, named Orchestra, and enabled Track instruments while keeping Direct Channel mapped to numeric Orchestra IDs `1..=16`.

## Context

Electron’s effect definition editor and runtime reconciliation preserve ownership across a chain move. Blue's existing isolated private gain supports a single classic mono opcode called once per stereo lane.

## Decisions

Reuse the existing strict recognizer. Constrain changes to the same entry, opcode, shape and location and use existing numeric lanes. Reject ambiguous scope and simultaneous edits to the processor and its placement. Exercise a simultaneous dry path to distinguish a strip edit from a Master edit. Other definitions and new parameter bindings remain separate.

## UI scope

No visible change. Existing effect definition, move and history commands are reused.

## Constitution and license review

Original Rust and tests in the existing GPL-3.0-or-later scopes. Blue's Electron and native engine sources are behavioral references. No new runtime, build or packaging dependencies, assets, platform integration, native bindings, helper responsibilities, Node dependency or grant. Check engine behavior only with controlled silent fixtures. Retain existing supported platform paths and failure handling.

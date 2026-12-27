## Why

A composer can save a draft, undo it or accept a remote edit while an Orchestra instrument is playing. The scheduled pass currently tries to replace the instrument on an ordinary project commit. The composer needs to choose when later notes start using new code and know which version the engine accepted, even after saving or changing editor windows.

## What Changes

- Phase 255a separates project editing from Apply to Audio for the existing single-assignment scheduled Orchestra profiles. Preserve both GenericInstrument and fixed-control BlueSynthBuilder eligibility.
- Show Modified, Applying, Failed or Next Play beside the selected body, independently of the project savepoint. Reconcile confirmed changes and initialization rollback with the actual sounding definition.
- Keep immediate performance controls, scheduled note moves and explicit Track and Machine commands. Prevent Save, Undo, Redo, ordinary project Apply and MCP edits from publishing Orchestra body changes.
- Verify an actual editor action through the managed engine and silent PCM capture. Later slices cover broader status projections and editor families.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` separates explicit instrument publication from committing edits.
- `host-execution` preserves live body qualification and fences explicit requests, including retries, and clarifies the MCP editing boundary.

## Impact

GPUI Orchestra, ProjectEditor and Player, native blue-host scheduling and focused tests. No new engine protocol, eligible instrument types, script execution, grants, serialized fields, WASM contracts or release changes.

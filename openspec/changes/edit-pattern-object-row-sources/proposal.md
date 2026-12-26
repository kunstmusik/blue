## Why

At 19808f0b5 timeline/structure/headers.rs opens GenericScore and navigates PolyObject, but reports a refusal for PatternObject. A composer must be able to edit the inner rhythm independently of which outer steps trigger it.

## What Changes

Bind the existing PatternObject editor to the source of a direct Pattern row. Keep other unsupported families explicit. Preserve independent Pattern Layer Group painting and transfer from 201.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — The desktop will open the correct embedded PatternObject grid by row and source identity.
- `project-editing` — A Pattern row source operation will validate the owning row and direct PatternObject key together before editing the grid through project history.

## Impact

Phase 202a affects the shared native and WASM implementation and its desktop consumers. Existing project XML stays compatible. No new dependency, permission or distribution change is proposed.

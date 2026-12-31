# Edit GenericInstrument code and comments in Orchestra

## Why

The existing Orchestra view displays one body and an assignment list. Composers need to move between an instrument's code, global text and comments without losing pending edits or switching the wrong assignment.

## What Changes

- Draft owner — Extend `apps/blue-gpui/src/project/draft.rs`, project session and history to retain the four editable instrument fields and protect hidden edits.
- View owner — Build the split Orchestra editor in `apps/blue-gpui/src/workbench/orchestra.rs` with the reference table, active tabs and inspection for embedded opcodes.
- Workbench owner — Integrate focus and detached frames, test selection, prompt cancellation, combined save and history, read-only and constrained cases in `workbench/orchestra_test.rs` and related tests.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Edit GenericInstrument code and comments in Orchestra.

## Impact

Desktop UI only. Existing XML, engine and project history contracts remain in force.

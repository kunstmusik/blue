# Manage instruments in the arrangement table

## Why

Composers need to build and revise a working Orchestra from the arrangement, independently of the selected code or comments tab.

## What Changes

- Table owner — Implement Use, ID and name cells, commit and cancellation in `apps/blue-gpui/src/workbench/orchestra` and test rejected input.
- Commands owner — Add creation and context commands, independent copy and paste, focused shortcuts and binding to current operations in `workbench/orchestra.rs` and the owning workbench.
- Integration owner — Verify history, stale events, selected assignment, file reload, generated CSD and a real offline Blue Engine render for a new instrument.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Manage instruments in the arrangement table.

## Impact

Desktop UI and a read-only query for whether an insertion slot is available in the portable document. Existing XML, engine and project history contracts remain in force.

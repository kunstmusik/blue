## Why

AudioFile browsing and missing-audio scans both outlive the initiating UI event. Workbench currently repeats token replacement, completion and shutdown checks across the two paths, making it easy for a late callback to clear a newer request.

## What Changes

- Group only the two project audio lookups under one Workbench owner. Give each lookup an independent cancellation slot.
- Preserve the exact project audio grant for pending browse and shared media imports. Discard undeliverable replies and reject revoked work even if a later grant names the same folder.
- Test supersession, out-of-order completion, transfer to the repair dialog and cancellation on retirement and drop.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

None. This internal refactor keeps the existing desktop-workbench AudioFile and missing-audio contracts.

## Impact

GPUI Workbench and its tests only. Composers keep the same picker, repair workflow, permission checks and undo history. No public API, XML, host service, dependency or packaging changes.

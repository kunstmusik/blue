## Why

A Machine editor can say that an instrument is applied while the composer is editing its replacement. The editor currently asks about committed history even when the visible code differs. A late compile failure can also be assigned to the revision current at completion. Composers need to know which instrument new notes will use and whether the code they see has actually been submitted.

## What Changes

- Phase 255c compares the selected Audio or Both Machine's instrument drafts with the acknowledged source and shows Modified, Applying, Failed or Next Play alongside Apply to Audio.
- Keep an earlier request busy independently of new text. Attribute diagnostics to matching code and discard obsolete compilation results.
- Share the model's existing source comparison. Keep Test, Apply Project Edits, controls, score scripts and execution permissions separate.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` makes the existing Machine Apply to Audio indication specific to visible source and the current pass.

## Impact

GPUI Machine editor and Player, the shared status enum also matched by the Track editor, a read-only Rust blue-data comparison and focused tests. Preserve the host requirement Replace a Machine instrument in a running pass. No new eligibility, protocol, serialized content, history operation, script execution, WASM binding or packaging change.

## Why

Today a composer can rename a saved BlueX7 in the Library Item Editor and change its comments. Adjusting the voice for future insertions requires a trip through an Orchestra assignment. The composer should be able to change the common voice settings directly while keeping earlier copies intact.

## What Changes

- Expose Algorithm, Key Transpose and Feedback on existing user BlueX7 drafts.
- Validate the three manual controls together with metadata and save once against the stored revision.
- Demonstrate independent Orchestra copies inserted before and after a library save, including history, reload and generated voice settings.

Phase 254g leaves diagrams, operator gates and envelopes, LFO, post code, resets, SysEx, other specialist editors and live parameter changes outside this change.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `project-editing` covers typed preparation, retained voice data and independent assignments.
- `desktop-workbench` covers detached controls, local drafts and revision-checked library publication.

## Impact

Changes touch the portable Rust resource editor and the GPUI Library Item Editor. Reuse the existing BlueX7 model, native SQLite store, Orchestra transfer and CSD generator. Preserve XML and database formats, project operations, WASM and JS contracts, permissions and deployment requirements.

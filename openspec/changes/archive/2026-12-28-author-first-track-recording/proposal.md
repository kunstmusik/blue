## Why

A saved project with an empty Track cannot import its first recording through Add AudioClip. The import needs a folder grant, while automatic discovery and manual repair both require an existing reference.

## What Changes

- Request explicit folder access on Add AudioClip in a saved project without a grant. Continue the same placement only while the original request is current.
- Verify the entire Rust authoring path from Welcome through automation, relative media, history, save and reopen.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — First Track import with session consent and cumulative authoring checks.

## Impact

The desktop shares the existing folder prompt, picker and validation. No changes to the XML format, engine, packaging or script grants.

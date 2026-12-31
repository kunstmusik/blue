# Proposal

## Why

A Linux user trying to close a modified example reported that Cancel and Don't Save did nothing. Save appeared to be the only way out, risking an unwanted overwrite. Tests which supply an answer directly cannot establish whether a rendered button works.

## What Changes

- Restore independent pointer and keyboard access to each choice on Linux, including when the dialog covers interactive content.
- Test the actual in-window prompt and the resulting close, quit and replacement decisions. Preserve existing safeguards for drafts, stale replies, cancelled saves and write conflicts.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Require reliable, isolated in-window prompt input and deliberate dirty-project decisions.

## Impact

GPUI desktop prompts and interaction tests only. Keep native dialogs on platforms that provide them. No project format, history, playback, build dependency or release default changes.

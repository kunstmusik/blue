## Why

A composer can add a second Send on another tap while a Clip plays, but the shared routing companion currently declines the same pair after save and reopen. This makes the two amounts unavailable for continued live editing.

## What Changes

- Allow one saved manual Pre Send and one Post Send on the same eligible stereo source, feeding the same or two distinct empty Subchannels. Both strips and all Subchannels must still output to Master.
- Verify the identity, tap, destination and enabled switch of both Sends. Keep basic dry and single-Send support. Leave inserts, panning, automated startup and other source arrangements outside this extension.
- Retain independently edited amounts through startup, preview and cancellation, history and real file-only shared playback.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Restore each saved amount during shared playback and handle startup edits.
- `csd-generation` — Reopen paired manual Pre and Post Sends for shared playback

## Impact

A first-match check can lose a Post-only edit or grant an unconfirmed path after an attachment swap. Keep unsupported startup graphs on the existing fallback and preserve the last confirmed sound. Preserve project XML, startup CSD, typed history and existing runtime grants.

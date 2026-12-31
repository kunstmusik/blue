## Why

A composer needs to inspect and preview an authored Track clip without hearing unrelated material, and use prepared media for more than a full-file event.

## What Changes

- Show the selected Track clip in the lower editor with a source waveform, authored timing and an explicit Preview action.
- Use the selected-only audition path for the authored excerpt, respecting source grants, timing, fades, cancellation and stale identities.
- Extend the prepared Track profile to bounded original-speed source excerpts with verified source and reader identity. Keep unsupported cases on the ordinary engine path.
- Verify preview isolation, source offsets, real audio output and safe fallback.

## Capabilities

### New Capabilities

None.

### Modified Capabilities

- `desktop-workbench` — Selected Track playback and scheduled media.

## Impact

Use the existing selection, native media observation and Player lifetime. Keep preview detached from committed history. Bound this scheduled increment to the existing one-Track one-reader contract and explicitly test nonzero offsets. Defer multi-reader sessions, scheduled stretch and live source replacement pending separate engine verification.

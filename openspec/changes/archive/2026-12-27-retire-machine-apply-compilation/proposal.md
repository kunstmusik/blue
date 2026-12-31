## Why

When playback finishes or fails during Machine Apply to Audio, a compilation already inside a granted host can continue after its result is unusable. The UI also copies the entire project twice beyond the worker snapshot.

## What Changes

- Cancel pending Machine compilations on retirement of their playback run, preserving explicit Apply and independent grant revocation.
- Reuse the playback snapshot at admission and borrow the current editable document at completion.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Retire pending Machine compilations on success, failure and Stop.

## Impact

Only GPUI playback coordination and ordinary headless tests change. No new permissions, engine protocol changes, project mutations or persisted data.

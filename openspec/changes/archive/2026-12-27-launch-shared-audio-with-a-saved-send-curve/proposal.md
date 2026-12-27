## Why

Reopening a project with a saved Send curve must preserve what the composer hears. A launch that quietly falls back to the fixed amount can make a mix sound different until the next edit.

## What Changes

- Qualify a shared Clips-first launch with one assigned stereo source Send, using the existing routing and automation contracts. Keep other preassigned shared automation out of scope.
- Bind the exact approved curve while the shared transport is parked, before voices can sound. Keep the Score join on its project clock.
- Protect first playback, stop, replay, changes to the curve and older engine behavior. Preserve the ordinary automated Score writer when starting with Score.

## Capabilities

### Modified Capabilities

- `desktop-workbench` — Launch shared Clips with a saved automated Send

## Impact

Rust compiler, engine adapter and desktop launcher ownership, focused tests and operating guidance. No new engine commands, XML or UI. Existing script and media boundaries remain in place.

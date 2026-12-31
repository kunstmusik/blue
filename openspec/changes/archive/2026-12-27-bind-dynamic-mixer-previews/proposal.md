## Why

Slot and token numbers can be reused after a live Mixer edit. A dragged fader must never write to a replacement strip or an earlier performance.

## What Changes

- Bind new return level and Send amount previews to the host-confirmed revision, stable target, parameter and incarnation.
- Expose the receipt-owned mapping for the desktop, and exercise preview, cancellation, stale replacement and engine denial directly.

## Capabilities

### Modified Capabilities

- `host-execution` — authenticate dynamic route controls.
- `csd-generation` — associate physical addresses with stable control identities.

## Impact

Rust model and managed host. The native wire, project format and regular channel API stay unchanged. Desktop activation follows independently.

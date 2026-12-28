## Why

A continuously automated gain follows the current control block. A manually edited gain needs a short ramp. Deleting an existing curve and then writing a scalar leaves an uncertain interval between commands. Verify that a paired value and mode can switch together without a second processor.

## What Changes

- Test the existing engine batch update and two numeric channels of one private processor with a controlled null-output Score.
- Compare captured samples through release and restoration and reject partial changes before integrating with the app.

## Capabilities

### Modified Capabilities

- `host-execution` — Qualify the transition from automatic to manual gain and back on an already installed processor.

## Impact

Native tests and evidence only. No change to shipping engine or desktop commands.

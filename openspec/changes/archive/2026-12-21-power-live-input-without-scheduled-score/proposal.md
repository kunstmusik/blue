## Why

Power currently fails on an enabled multi-instrument arrangement when its Score and Clips cannot use the shared scheduler. The user needs the project orchestra available for live input.

## What changes

- Fall back to a parked live-input graph on explicit Power when the shared scheduler declines the project.
- Expose the installed numeric instruments to managed MIDI input.
- Keep the mixer and always-on helpers running after the finite render tail would have expired.
- Give each held MIDI key an independent Csound note identity.
- Keep ordinary Play and shared Score and Clips qualification independent.

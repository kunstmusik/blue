## ADDED Requirements

### Requirement: Tapered mixer faders

The Mixer SHALL support relative drag, accessible slider keys, double-click unity reset and exact numeric entry on source, return and Master strips. A completed change SHALL produce one history entry.

#### Scenario: Relative motion

- **WHEN** the user presses away from the cap, drags up and releases
- **THEN** the level starts from the authored value, moves along Electron’s cubic taper and commits once to the named strip

#### Scenario: Cancel or return to origin

- **WHEN** the pointer returns to its starting point or the gesture is cancelled by Escape, blur, lost capture, stale state, zoom or layout change
- **THEN** the original precision remains intact and neither history nor playback changes

#### Scenario: Alternative input

- **WHEN** the user operates the keys, resets the cap or enters a number
- **THEN** each accepted edit shows the resulting dB value and can be undone. Invalid text and abandoned composition cannot publish

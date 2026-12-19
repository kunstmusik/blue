## ADDED Requirements

### Requirement: Measured mixer displays

When enabled, each strip SHALL display its own measured RMS bars, sample peaks, numeric held peak, overload state and calibrated ruler. Transient readings and clearing SHALL leave the saved project and playback unchanged.

#### Scenario: Measure and clear

- **WHEN** a stereo strip receives different levels on the two sides including a full-scale peak and the user clears that strip
- **THEN** separate bars and the maximum held peak reflect the actual signal. Clear resets its peak and clip state, leaves neighboring strips intact and permits fresh samples

#### Scenario: Clear during a burst

- **WHEN** a full-scale burst is followed by silence between repaints and the composer clears the held reading
- **THEN** the burst was visible before clear, previously observed frames cannot relatch it, and a later overload on the same output is still detected

#### Scenario: Choose a scale

- **WHEN** the user selects a supported profile or changes window size, app zoom or dock presentation
- **THEN** ruler, bar, marker and overload indicators use the same scale and remain legible, with fader and routing controls reachable

#### Scenario: Idle or obsolete values

- **WHEN** metering is stopped, unavailable, disabled, or a new performance replaces the current run
- **THEN** the display distinguishes unavailable readings from a measured signal and never carries an old strip’s levels into the next run

## ADDED Requirements

### Requirement: Display live BlueX7 automation in the open editor

An open BlueX7 editor SHALL display confirmed automated operator values from the current playback binding as read-only transient state.

#### Scenario: Live observation

- **WHEN** a confirmed pass reports a new value for the selected automated operator
- **THEN** only its matching display changes and no manual write is sent

#### Scenario: Lost ownership

- **WHEN** the pass or assignment changes before an observation returns
- **THEN** the old sample cannot appear on another voice and the saved value or an explicit unavailable state replaces live data

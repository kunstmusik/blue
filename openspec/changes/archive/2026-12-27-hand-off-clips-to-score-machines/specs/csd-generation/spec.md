## ADDED Requirements

### Requirement: Root Track Machines in a shared Score

The launcher SHALL admit direct literal SCORE Machines on sounding root Tracks in a script-free synth graph and keep private bin numbers outside the Score target set.

#### Scenario: Timed public notes

- **WHEN** a root Track holds a literal Machine and a private Audio Machine occupies a bin
- **THEN** Check Playback and launch accept eligible notes, retain their transformed timing and Track identity through reload and keep the private target separate

#### Scenario: Unsafe handoff

- **WHEN** the shared Score addresses a private bin number, exceeds clock limits or requires an unsupported Machine mode or script
- **THEN** a Machine handoff check reports the blocker and preparation refuses without executing a host
- **AND** a recording scene with nonempty Score Tracks remains ineligible before recording access

#### Scenario: Incompatible sibling and instrument range

- **WHEN** a sounding root Machine shares a Score with an active Track AudioClip
- **THEN** Check Playback of an ordinary bin reports the same unsupported Score as preparation and respects mute and solo selection
- **AND** an enabled startup target or complete fractional event p1 above 2147483647 is refused even when its integer part would fit

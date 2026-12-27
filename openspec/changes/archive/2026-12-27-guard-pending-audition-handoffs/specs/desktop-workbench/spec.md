## ADDED Requirements

### Requirement: Pending performance admission before selection audition

A parked Project Audio session SHALL refuse a new selection audition or separate handoff while Blue Live has a wanted preparation or armed repeat, or a Score or Clips transport request awaits confirmation. The desktop SHALL recheck ownership after separate audition consent and protect accepted handoffs from new Blue Live preparation.

#### Scenario: A trigger is preparing

- **WHEN** the composer triggers a Blue Live cell before a separate audition confirmation returns and its batch is still preparing
- **THEN** the confirmation cannot surrender Project Audio or cancel the trigger

#### Scenario: A launch has no receipt

- **WHEN** the latest observation is parked but a Score or Scene start has been submitted
- **THEN** a previously captured audition request cannot reserve the same performer during that transition
- **AND** a rejected start allows fresh audition admission if the session remains idle

#### Scenario: A handoff is being decided

- **WHEN** a separate audition has requested release of Project Audio and the worker has yet to confirm release
- **THEN** new Blue Live trigger and repeat preparation cannot start and Repeat cannot change project history even if the input port disappears
- **AND** after a refusal the temporary wait notice clears before a fresh trigger can use the original input run without replaying blocked work

#### Scenario: Stop during separate audition release

- **WHEN** the engine still reports a parked session and the composer stops transport while a separate audition release is outstanding
- **THEN** Stop revokes the reservation and a delayed approval cannot start an audition or restore audio
- **AND** Stop on an idle parked session without a reservation keeps Project Audio powered

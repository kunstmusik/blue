## ADDED Requirements

### Requirement: Distinguish a private filter call from its same-named numeric macro

An eligible ordinary Score pass with one verified numeric definition SHALL distinguish a same-named private filter call and macro references in a single isolated Master Post effect. The generated live program SHALL preserve the two gains and keep the original opcode and macro names private to the authored project.

#### Scenario: Insert, remove and restore the filter

- **WHEN** the approved filter uses the matching macro on the filtered left result and the direct right input
- **THEN** both gains follow the confirmed processor envelopes and restoring the effect starts fresh filter state

#### Scenario: Reject ambiguous or unconfirmed dependencies

- **WHEN** the current source, owner, call or macro use cannot be matched to the running definition
- **THEN** the previous audio continues and the edit cannot publish an arbitrary new program

#### Scenario: Keep the direct channel stable

- **WHEN** a cutoff edit would overlap two processors that both scale the direct channel
- **THEN** the edit waits for the next Play and the current processor keeps sounding

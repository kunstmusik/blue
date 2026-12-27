## ADDED Requirements

### Requirement: Detached effect opcode body preparation

The portable resource editor SHALL prepare changes to existing private effect UDO bodies and comments together with supported parent edits as one validated replacement, leaving the source immutable.

#### Scenario: Preserve unrelated effect data

- **WHEN** a private occurrence is edited in a list containing identical definitions and the result is reloaded
- **THEN** only the requested body and comments change, with original declaration order, names, signatures, styles, effect port counts, enabled state, widget and parameter identities, bindings and automation preserved
- **AND** explicitly supplied valid parent edits can be applied in the same replacement, including adding or clearing optional parent code

#### Scenario: Reject the entire replacement

- **WHEN** a batch includes a foreign or stale occurrence, a repeated target, invalid text, an instrument knob edit or an invalid parent port count
- **THEN** preparation rejects the batch without exposing partial changes or mutating the source

#### Scenario: Copy before and after a private edit

- **WHEN** typed Mixer operations insert the original effect before the fader and the edited version after it
- **THEN** the copies own distinct private definitions and undoing and redoing the second insertion restores the corresponding project states and runtime identities
- **AND** after project save and reload, realtime and disk CSD each call the correct body for each copy

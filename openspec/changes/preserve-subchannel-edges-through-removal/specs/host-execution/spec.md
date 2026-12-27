## ADDED Requirements

### Requirement: Preserve Send and output ownership through Subchannel removal

The running Score Mixer SHALL remove a qualified Subchannel with its outgoing Sends, retarget surviving inputs once to the final Master and preserve their authored identity, amount, gate and tap. Undo SHALL restore the original routing without reviving stale runtime controls.

#### Scenario: Several paths into a Subchannel

- **WHEN** a composer removes a Subchannel receiving Pre and Post Sends and a main output
- **THEN** only enabled paths contribute at the corrected destination and every surviving Send keeps its identity, amount and tap

#### Scenario: Restore outgoing and disabled Sends

- **WHEN** the composer undoes removal of a Subchannel that fed a second Subchannel
- **THEN** the original ordered edges and gates return, with new runtime ownership for the recreated strip, and stale or cyclic edits cannot change them

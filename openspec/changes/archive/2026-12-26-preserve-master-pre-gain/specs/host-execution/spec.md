## ADDED Requirements

### Requirement: Independent Master Pre delivery during fixed rack playback

The managed Score pass SHALL retain the stock gain writer and bypass gate through qualified Post changes and MUST NOT restore the wet signal ahead of a declined attenuation.

#### Scenario: Change both taps on a held note

- **WHEN** the composer changes Pre gain and bypass and edits qualified Post processing
- **THEN** the same managed pass delivers the stock control and gate independently of the Post revision without restarting the note

#### Scenario: Decline a restored gain

- **WHEN** restoring a cancelled gain preview is refused before a gate opening
- **THEN** the gate waits for safe control delivery and the prior mix remains available

#### Scenario: Attempt to duplicate the Pre gain through a Post update

- **WHEN** a caller requests a Master Post slot with the identity of the running Master Pre insert, even after rewriting the processor to a literal
- **THEN** the host rejects the candidate before sending any change to the engine
- **AND** the original Pre processor remains available for manual gain, bypass and Undo

#### Scenario: A requested Pre bypass fails

- **WHEN** the engine declines the bypass and the composer increases the affected gain
- **THEN** the increase waits for a confirmed close or for a superseding request to keep the processor active
- **AND** lower levels and unrelated controls remain available

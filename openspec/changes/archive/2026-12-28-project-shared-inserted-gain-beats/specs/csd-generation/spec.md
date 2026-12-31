## ADDED Requirements

### Requirement: Project an inserted gain on the shared launcher beat clock

The portable model SHALL keep the authored project beats of an eligible inserted Master Post gain on a matching shared launcher. A shared proposal SHALL be distinct from an ordinary Score projection and SHALL NOT by itself authorize a host or manual write.

#### Scenario: A gain joins a prepared shared graph

- **WHEN** one eligible continuous linear gain is pasted on the otherwise unchanged empty-start shared processor graph
- **THEN** the proposed points retain the original project beat positions even at non-unit tempo
- **AND** undo and redo preserve the intended processor and parameter identity

#### Scenario: Reject a borrowed clock

- **WHEN** an ordinary Score, foreign launcher, unsupported profile or changed routing is substituted
- **THEN** the shared proposal fails and grants no access to the confirmed processor

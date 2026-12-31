## ADDED Requirements

### Requirement: Move a ringing delay between acknowledged chains

The desktop SHALL route a supported move of an already sounding private delay, including Undo and Redo, to its current strip, tap and position in the same Score pass. It SHALL NOT substitute an unrelated processor with an identical name or treat a refused placement as confirmed.

#### Scenario: Transfer and undo

- **WHEN** the composer moves a qualified Master Post delay onto a source, moves it across a Send or onto an eligible Subchannel, then undoes the move
- **THEN** the audio at each accepted position reflects the ordered chain without retriggering the source or replacing the retained processor
- **AND** a subsequent rejected position leaves the confirmed sound and history recoverable

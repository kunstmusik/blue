## ADDED Requirements

### Requirement: Preserve an audible Mixer processor during failed native preparation

The native Mixer SHALL retain the confirmed chain and its output if a new processor fails compilation or initialization while an earlier processor is sounding.

#### Scenario: Prepare another processor in a running bank

- **WHEN** the engine refuses a candidate before publication
- **THEN** the existing chain remains audible without a new applied revision, an unowned live processor or a pending reservation or an unintended change in signal
- **AND** a fresh eligible request can be prepared and adopted against the confirmed revision

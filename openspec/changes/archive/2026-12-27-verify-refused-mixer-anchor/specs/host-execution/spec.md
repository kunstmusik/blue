## ADDED Requirements

### Requirement: Retain confirmed Mixer ownership after a submitted insertion is refused

The host SHALL exclude an unchanged refused installation from later full Mixer submissions until explicit recovery. An unrelated edit SHALL NOT implicitly authorize a retry.

#### Scenario: A subsequent image still contains the refused effect

- **WHEN** a submitted insertion is explicitly refused and a dependent move or a paste on a different chain offers an image still containing it
- **THEN** the host sends no second installation and retains the last confirmed routing targets
- **AND** undoing just the later operations does not retry the refused effect

#### Scenario: The composer restores the confirmed image

- **WHEN** the composer undoes the refused insertion as well as its successors
- **THEN** the host recognizes the confirmed placement without installing a duplicate processor or retrying the refused descriptor

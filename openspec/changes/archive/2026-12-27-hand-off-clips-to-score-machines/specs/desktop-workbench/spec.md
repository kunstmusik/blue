## ADDED Requirements

### Requirement: Return a private Machine bin to literal Score notes

A Clips-first run SHALL permit Join Score and a quantized Return to an eligible root Track Machine in the same managed session.

#### Scenario: Cancel then return

- **WHEN** a composer launches a private Machine loop, joins the Score, cancels its queued bar Return and later returns that Track at a bar boundary
- **THEN** the override sounds through the cancelled crossing, its Score notes replace it at the accepted crossing and the other Track continues on the same clock
- **AND** the held sibling retains phase across the crossing and the following bar plays the next Score phrase

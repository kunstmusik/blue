## ADDED Requirements

### Requirement: Reach Mixer chains in a constrained view

The desktop SHALL keep chain rows and empty-chain commands reachable without requiring Mixer maximization or changing the saved dock size.

#### Scenario: Navigate a scrolled strip

- **WHEN** the composer navigates to a chain or entry outside the current Mixer viewport
- **THEN** the active target is revealed within the available bounds and actions address that target
- **AND** scrolling the source region does not displace Master horizontally

#### Scenario: Preserve the focused editor

- **WHEN** an editor has text focus or a chain changes while an action is pending
- **THEN** navigation respects the editor and stale actions cannot select or change a different processor

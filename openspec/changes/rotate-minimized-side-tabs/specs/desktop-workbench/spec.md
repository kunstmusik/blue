## MODIFIED Requirements

### Requirement: Collapsed rail and slideout labels match Electron

Rail buttons and slideout headers SHALL display Electron's `auxiliaryRailLabel` text while preserving full panel titles for tooltips, accessibility labels, and `blue-rail-{title}` selectors. Minimized side buttons SHALL rotate each label as one readable line, top to bottom on the left and bottom to top on the right. Bottom buttons and slideout headers SHALL remain horizontal.

#### Scenario: Minimized panel rail labels match Electron

- **WHEN** panels such as `Score Object Editor` or `Score Object Properties` are minimized to the bottom rail or opened as a slideout
- **THEN** the visible rail button and slideout header display Electron's `auxiliaryRailLabel` (`"Score Editor"`, `"Properties"`, etc.) while tooltips, accessibility labels, and `blue-rail-{title}` selectors preserve the full panel title

#### Scenario: Minimize groups on both sides

- **WHEN** groups containing several panels are minimized on the left and right
- **THEN** each side shows an upright restore action followed by ordered, vertically elongated buttons sized for the rotated labels, including Properties and Output without extra abbreviations
- **AND** the entire visible button responds as one target with matching hover, focus and active bounds

#### Scenario: Reach the last panel at high zoom

- **WHEN** a short window or increased application zoom leaves insufficient height for all side buttons
- **THEN** each side scrolls vertically to every button without shrinking or overlapping labels, and clipped portions cannot intercept input outside the rail
- **AND** selecting the last button opens that panel’s slideout without changing the other rail’s scroll position

#### Scenario: Keyboard traversal with overflow

- **WHEN** the composer tabs to a previously offscreen button on either side, including after a zoom change
- **THEN** scroll it into view with visible focus and reveal its panel with Enter or Space

#### Scenario: Restore and move a minimized panel

- **WHEN** a user reveals, dismisses, pins or restores a panel, moves it to another edge and minimizes it again
- **THEN** the same panel uses its destination’s orientation and hit area without duplicated panes or stale targets
- **AND** Reset Windows restores the normal layout with no leftover rotated labels

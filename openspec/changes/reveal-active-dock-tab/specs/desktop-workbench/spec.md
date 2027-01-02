## MODIFIED Requirements

### Requirement: Scroll overflowing workbench dock tabs

Horizontal dock groups in main and floating frames SHALL expose hidden tabs in each available direction without changing selection when scrolling.

#### Scenario: Discover and reveal a hidden tab

- **WHEN** tabs extend beyond the viewport
- **THEN** a subtle fade and clickable chevron appear on each obscured side and disappear at that limit without moving neighboring tabs or fixed controls
- **AND** clicking reveals the nearest obscured tab in that direction without activating it

#### Scenario: Browse with a wheel or trackpad

- **WHEN** the pointer is over the tabs and the composer scrolls vertically or horizontally
- **THEN** either axis moves the row horizontally, using the dominant axis once for a diagonal gesture and respecting continuous scroll deltas
- **AND** scrolling down reveals later tabs and scrolling up reveals earlier tabs without scrolling the panel beneath

#### Scenario: Bound changes to the actual tab row

- **WHEN** the user scrolls, resizes, zooms, closes or moves tabs
- **THEN** the range stops at the first and last tab with no reserved blank tail and vanishes when the tabs fit
- **AND** dragging to the end, hover close, panel menus, fullscreen and group moves remain available

#### Scenario: Reveal a new selection

- **WHEN** the active panel changes or a focused tab is navigated with Left, Right, Home or End
- **THEN** reveal the newly active or focused tab within the group without affecting another group or intercepting editor keys
- **AND** subsequent manual browsing remains in place until a new reveal is requested

#### Scenario: Reveal the current selection again

- **WHEN** app zoom changes or the user explicitly requests the already selected panel with the Window menu or its shortcut
- **THEN** the active label is brought into the visible tab strip at the new scale, showing its leading portion if it is wider than the available space
- **AND** an explicit command affects only the requested group and subsequent ordinary redraws preserve manual browsing

## ADDED Requirements

### Requirement: Bind a horizontal slider alongside an inert selector

The host SHALL accept the qualified manual horizontal slider as the gain of the live selector comparison only when its authored value, range, resolution, parameter and two widget identities are valid. A positive widget resolution sets the required step. A nonpositive widget resolution retains continuous control within the authored range. The automation parameter resolution is independent.

#### Scenario: Commit a stepped control and selector

- **WHEN** an eligible slider value and label change together on a confirmed installation
- **THEN** the pair is staged on the same revision and the gain follows the existing ramp

#### Scenario: Refuse a stale or off-grid write

- **WHEN** a request uses a replaced widget, stale handle or a value outside the authored grid
- **THEN** it cannot change the confirmed controls or enter a pending publication

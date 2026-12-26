## ADDED Requirements

### Requirement: Repeatable visual and accessibility regression checks

Blue SHALL support opt-in, repeatable desktop captures with checked route and viewport identity. Ordinary desktop checks SHALL independently exercise accessibility and geometry.

#### Scenario: Refresh comparison images

- **WHEN** a developer captures the desktop with the documented fixture
- **THEN** each requested size contains Welcome and every expected active panel, with no changes to user documents or preferences

#### Scenario: Invalid destination

- **WHEN** a capture destination contains previous work
- **THEN** capture refuses to overwrite it

#### Scenario: Control regression

- **WHEN** a checked control loses its accessible name or leaves the tested viewport
- **THEN** an ordinary desktop test fails independently of screenshots

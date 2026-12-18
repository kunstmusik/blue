## ADDED Requirements

### Requirement: Proportional and authored fonts

The desktop SHALL register Blue's bundled Roboto fonts before the first window and retain separate monospace text for code and engine output. Registration failures MUST leave the workbench usable with a diagnostic. Application typography MUST preserve authored Blue Synth Builder family, size and style.

#### Scenario: Machine without user-installed Roboto

- **WHEN** the workbench initializes its text system
- **THEN** bundled Roboto is available to the proportional theme and the four regular, bold, italic and bold italic variants can be selected independently

#### Scenario: Unusual label size

- **WHEN** an existing project includes a BSB font below the UI text size minimum
- **THEN** opening and saving retain the original value regardless of the active theme

### Requirement: macOS bundle identity

The local macOS application bundle SHALL declare the existing Blue icon and carry its bundled fonts' copyright and license.

#### Scenario: Build the app bundle

- **WHEN** the developer runs the macOS staging script
- **THEN** the declared icon resolves to the Blue ICNS in Resources and the font notice and license are present

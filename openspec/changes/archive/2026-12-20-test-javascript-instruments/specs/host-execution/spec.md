## ADDED Requirements

### Requirement: JavaScript instrument compilation in desktop projects

Blue SHALL compile the enabled JavaScript instrument in the authorized project session and preserve its generated orchestra text.

#### Scenario: Generated orchestra

- **WHEN** a granted instrument emits orchestra code
- **THEN** the desktop compile uses the result in the selected instrument

#### Scenario: Failure

- **WHEN** instrument generation fails
- **THEN** the user gets a diagnostic and the previous result cannot play

## ADDED Requirements

### Requirement: Canonical Rust desktop design

The Rust desktop SHALL own the Blue design system. Changes SHALL compare against Electron, follow the documented typography roles, component geometry and interaction states, and explain intentional differences.

#### Scenario: Application text and controls

- **WHEN** changing an application-owned panel
- **THEN** contributors consult DESIGN.md and docs/typography.md, use the applicable roles and check layout, states and scaling against matched Electron views

#### Scenario: Project-authored interface

- **WHEN** a control has authored typography or nested group bounds
- **THEN** the design review preserves those choices and checks painting and hit testing independently of application defaults

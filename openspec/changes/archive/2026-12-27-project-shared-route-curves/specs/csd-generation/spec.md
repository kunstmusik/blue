## ADDED Requirements

### Requirement: Project shared route automation in project beats

The shared runtime projection SHALL keep eligible live route points in authored beats and distinguish release from a constant hold. Ordinary Score projections SHALL retain pass-relative seconds.

#### Scenario: Distinct clocks

- **WHEN** identical points are prepared for the shared writer and an ordinary Score with a non-unit tempo or offset
- **THEN** the shared projection retains authored beat coordinates and only the ordinary projection uses the pass clock

#### Scenario: Unqualified writer

- **WHEN** the running plan, route binding, control domain or parameter is ineligible
- **THEN** the model cannot grant a new curve or broaden shared startup admission

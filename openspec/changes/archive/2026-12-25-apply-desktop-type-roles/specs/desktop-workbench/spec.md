## ADDED Requirements

### Requirement: Desktop type roles

Application-owned GPUI text SHALL use Blue’s seven roles with paired size and line height, a minimum 11-unit application size at 100% zoom and explicit ownership for exceptions.

#### Scenario: Scale a role

- **WHEN** changing zoom
- **THEN** type and line height scale together and Headline retains bold emphasis at the Body metrics

#### Scenario: New raw size

- **WHEN** application code assigns an unapproved text size
- **THEN** ordinary desktop tests report the location while documented authored values remain independent

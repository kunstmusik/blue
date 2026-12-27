## ADDED Requirements

### Requirement: Verify installed curves before a live routing change

The host SHALL require a matching live control, confirmed definition and attachment for every required dynamic lane and preserve each held lane across ordinary routing changes. It SHALL keep existing safety closures independent of admission.

#### Scenario: Retain a completed curve

- **WHEN** the peer installs a curve and then acknowledges a compatible new path
- **THEN** that curve retains ownership with the new control generation and can be edited and released using the new handle

#### Scenario: Reject an unconfirmed dependency

- **WHEN** a proposed graph needs a missing installation, a partially released control or a changed attachment
- **THEN** the host declines before publication or a no-op acknowledgement, with no transfer of the prior lane

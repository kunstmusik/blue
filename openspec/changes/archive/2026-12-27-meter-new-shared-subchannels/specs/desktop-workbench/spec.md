## ADDED Requirements

### Requirement: Display shared Subchannel meters

When a qualified metered shared launcher owns a new Subchannel the desktop SHALL display only samples for that confirmed owner. It SHALL clear retired readings and reject stale peak resets without a project edit.

#### Scenario: Restore a Subchannel on the same pass

- **WHEN** a sounding Subchannel disappears and is restored through Undo
- **THEN** the restored strip awaits fresh measurements and cannot inherit the removed strip's peaks
- **AND** the original source and Master meters continue reporting

## ADDED Requirements

### Requirement: Windows export destination identity

The desktop SHALL verify the selected output directory identity for render and CSD publication and the confirmed existing instrument file identity before replacement on Windows. It SHALL refuse publication when the identity changes or cannot be verified.

#### Scenario: Same path has a different directory

- **WHEN** another directory occupies the reserved output directory path at the final check
- **THEN** the export fails without publishing into the replacement

#### Scenario: Replacement matches the instrument stamp

- **WHEN** a different file of identical size and modification time replaces the confirmed instrument after worker verification and before the publication check
- **THEN** the export reports a conflict and preserves the competing file

#### Scenario: An open handle prevents instrument replacement

- **WHEN** a reader denies delete sharing during replacement
- **THEN** publication fails, the original survives and a newly confirmed export can succeed after the reader closes

### Requirement: Export staging ownership

The desktop SHALL check ownership before publishing or cleaning up a staged CSD or instrument export on every supported desktop.

#### Scenario: Another writer substitutes the staged file

- **WHEN** a different file occupies the temporary name before confirmation, cancellation or final publication
- **THEN** the desktop neither publishes nor removes that file and preserves any existing destination

#### Scenario: A moved parent has a replacement with the same temporary name

- **WHEN** the reserved CSD output folder is moved and a different folder contains a file at the original stage path
- **THEN** the desktop rejects publication and leaves the other writer's file intact

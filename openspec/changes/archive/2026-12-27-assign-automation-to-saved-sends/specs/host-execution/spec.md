## ADDED Requirements

### Requirement: Assign a curve to a saved manual Send during shared playback

For eligible shared playback the host SHALL support live automation on a confirmed initially manual Send only when the negotiated engine, active target, authored site and session clock all match.

#### Scenario: Assign and restore

- **WHEN** a composer assigns a curve to that Send, edits the curve and removes the assignment
- **THEN** the running Send follows the confirmed curve and returns to the stored manual amount without restarting its source

#### Scenario: Unsupported or stale owner

- **WHEN** the initial Send capability is missing or the confirmed owner no longer matches the request
- **THEN** the host does not address an unverified writer or report the unsupported edit as sounding

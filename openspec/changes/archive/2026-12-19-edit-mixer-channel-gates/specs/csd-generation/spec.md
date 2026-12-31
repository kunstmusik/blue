## ADDED Requirements

### Requirement: Independent send inclusion and output reachability

The compiler SHALL distinguish an included route from a path reaching Master. Muting an explicitly soloed return closes its outgoing gates while preserving inclusion of upstream sends to that solo.

#### Scenario: Muted solo with a dry path

- **WHEN** a single unmuted source sends to a muted soloed return and both outputs feed unmuted Master
- **THEN** the ordered gates for send, source output, return output and Master output are 1, 0, 0, 0. The source indicates an included send with no reachable audible output and the rendered signal is silent

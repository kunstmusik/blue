## ADDED Requirements

### Requirement: Honor bypass on the same live processor

The worker SHALL validate the retained processor token independently from its bypass flag, including during recovery and history changes.

#### Scenario: Reject a bypass

- **WHEN** a bypass proposal fails or refers to a transferred processor that no longer owns its slot
- **THEN** neither a subsequent gate request nor an unrelated routing edit can silently authorize the declined bypass
- **AND** the last confirmed chain continues on a conclusive refusal

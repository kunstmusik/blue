## ADDED Requirements

### Requirement: Preserve shared gain through Stop All Clips

An installed automated Master Post gain SHALL keep following the shared project beat while Stop All Clips leaves the Score running.

#### Scenario: Relaunch a Clip at a later grid crossing

- **WHEN** the Score continues after Stop All Clips and a Clip launches at a quantized crossing
- **THEN** the same running session and gain owner remain active
- **AND** the resumed Clip is processed at the current project beat without a gain restart

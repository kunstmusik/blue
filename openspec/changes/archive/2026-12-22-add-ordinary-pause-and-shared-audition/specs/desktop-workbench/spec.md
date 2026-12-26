## ADDED Requirements

### Requirement: Ordinary playback pause and resume controls

The workbench transport SHALL expose Pause and Resume controls for active `Stock`, `Scheduled`, and `TrackMedia` RuntimeScore runs while leaving non-RuntimeScore passes without a pause control.

#### Scenario: Pause and resume ordinary playback

- **WHEN** ordinary `Stock`, `Scheduled`, or `TrackMedia` playback is active
- **THEN** `runtime_pause_control` returns `RuntimePauseOwner::Ordinary`, Pause freezes the displayed position, Resume continues playback, and Stop exits cleanly from either state

#### Scenario: Non-RuntimeScore run omits pause control

- **WHEN** playback runs through a raw `START_QUALIFIED` or CLI fallback pass
- **THEN** `runtime_pause_control` returns `None`

### Requirement: Shared in-engine ScoreObject audition

When powered Project Audio runs on a session advertising `runtime-score-shared-audition-v1`, auditioning an eligible non-`AudioClip` selection SHALL play in-engine without prompting or tearing down Project Audio, and otherwise fall back to separate rendering.

#### Scenario: Eligible selection auditions in-engine

- **WHEN** Project Audio is active with `supports_shared_audition` and the selected ScoreObjects compile to a compatible `PreparedScheduledScore`
- **THEN** `LauncherCommand::Audition` plays in-engine without showing the yield dialog, and Stop sends `LauncherCommand::StopAudition` while keeping Project Audio powered

#### Scenario: Ineligible selection falls back safely

- **WHEN** the engine lacks `runtime-score-shared-audition-v1`, runs live-only input, the selection includes an `AudioClip`, or the compiled score is incompatible with the live session
- **THEN** audition falls back to the existing yield confirmation and separate-render workflow

#### Scenario: Launcher pause is unavailable during audition

- **WHEN** a shared audition owns Project Audio transport
- **THEN** `runtime_pause_control` does not offer Pause/Resume until the audition ends

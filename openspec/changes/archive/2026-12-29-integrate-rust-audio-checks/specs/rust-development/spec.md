## ADDED Requirements

### Requirement: Rust desktop audio verification in branch CI

The desktop push and pull request workflows SHALL request read-only checks, test installers and silent native audio verification independently on develop, main and codex/rust-gpui. Audio verification SHALL exercise the Rust host on Windows, macOS and Linux against the built engine and stock Csound, keeping reference coverage and independent manual reruns available.

#### Scenario: An audio regression on a desktop branch

- **WHEN** either named Rust playback or Clips loopback case fails, is filtered out or is skipped on a target
- **THEN** the audio job on that target fails and other targets and test installers can still run

#### Scenario: An isolated audio rerun

- **WHEN** a contributor requests just the acoustic workflow
- **THEN** the same audio matrix runs without triggering installer builds or publishing a release

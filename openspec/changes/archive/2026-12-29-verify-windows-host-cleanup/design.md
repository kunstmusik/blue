## Context

At d933517a2 the host checks on Windows include engine and MIDI library filters. The separate rust/crates/blue-host/tests/external.rs integration target exercises PowerShell Job Object retirement.

## Decisions

Use the existing physical-midi job with its locked host feature set and Rust working directory. Run the one named Windows case with exact selection. Check both the process exit and the named pass so filtering out all tests cannot succeed. Protect the runner condition, command and result in the workflow tests.

The fixture owns a disposable directory and fixed test commands. Do not execute any project input. Retain the existing Unix coverage and run the early exit and cancellation cases on macOS and Linux for comparison.

## Risks and verification

PowerShell startup, pipe inheritance and the fixture timeout need a hosted Windows run. Report this separately from shell simulations. Keep hardware outside this check. Reverting the CI step and its guards rolls back the added workload.

## UI scope

No visible change. Only test selection changes.

## Constitution and license review

Original workflow changes in the existing repository scope use the existing Rust fixture and tools. No new dependencies, distributed files, production helpers, execution permissions or packaging changes.

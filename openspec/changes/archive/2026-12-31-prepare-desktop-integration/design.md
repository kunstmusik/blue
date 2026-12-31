## Context

Integration steps 396–398 arrived after roadmap phases 396–406 had landed. Use phases 407–409 while retaining the requested order and review boundary.

## Decisions

Bind the qualification record to the tested Git revision. Verify push checks and commit-specific packages first. Require the same two exact push refs in the job and the PowerShell script. Keep the repository, event, runner and virtual disk safety checks independent. A PR must exercise the reference workspace without attaching a virtual disk. Keep the Develop and PR workflow names and the transitional triggers. Reserve deployment checks for the default branch.

## Risks and verification

Test branch allowlist drift in both directions, missing guards and PR coverage. Check named Windows transport cases and installed DLL credentials separately. Use the bounded watcher only for confirmed runner acquisition failures. Check the final PR head and its tested merge revision separately. Preserve failed timing trials and hardware limits. Stop before merge and leave the PR in draft.

## UI scope

No visible change. CI branch selection, workflow guards and qualification evidence do not affect the desktop interface.

## Constitution and license review

Original workflow tests and documentation in the existing repository scope. No runtime, build or packaging dependencies, new Node sites, copied code, assets, license changes or distribution changes. No change to authored data, history, desktop behavior or release defaults.

## CI correction

The final branch run missed the owner notification after successful engine destruction on Apple silicon. Request replies and subscription delivery are independent. Establish state delivery on the legitimate local test owner before the final observation and verify the specific destroyed state. Keep the existing assertions and full job matrix. This is original test code in the existing GPL-3.0-or-later application scope with no runtime or dependency change.

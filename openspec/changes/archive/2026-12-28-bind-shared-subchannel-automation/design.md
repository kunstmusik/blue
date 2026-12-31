## Context

The shared Score owns bound compiled channels while the parked launcher installs the independent Send controls. Electron live-routing-controls is the behavioral reference.

## Decisions

Validate exact owner, parameter, range, channel and generation before installation. Use a private validated binding in the existing shared revision. Native capability `runtime-score-shared-launcher-automation-v1` and flag `0x80` opt into the Mixer clock for this lane before launch, in Clips, during Score participation and while parked. The original Score-only clock is unchanged for unmarked clients. See `native/blue-engine/README.md`. Keep unrelated manual writes locked, refuse conflicting refreshes and preserve the current acknowledged curve until the session ends or a qualified ownership transition succeeds.

## Risks and verification

Test matched binding, conflict refusal, safe refresh and manual lockout. Check stereo captures at launch and transport transitions. Distinguish startup support from editing a sounding level. Distinguish simulated checks, real silent engine captures and any unavailable hardware or platform evidence.

## UI scope

No visible change. This change concerns compiler or host behavior and its tests.

## Constitution and license review

Original Rust, native C++ and tests in their respective existing license scopes. No new dependencies, assets, native services or grants.

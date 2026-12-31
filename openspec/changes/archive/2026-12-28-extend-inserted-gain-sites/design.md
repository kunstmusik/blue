## Context

Electron orders processors and Sends at each Pre and Post site in live-mixer-plan.ts. Blue already retains the placement separately from the effect definition and automation binding. A separate insertion allowlist excludes Source Post, both Subchannel chains and Master Pre.

## Decisions

Reuse the proven ordered graph, strip keys, tap and number of preceding Sends. Retain ordinary pass, automation, ownership, capacity and unchanged topology checks. Require the same placement for point, mode and manual control changes on a confirmed writer. Preserve manual-only and shared transport restrictions. Master processes last.

## Releasing an installed writer

The host maps the authored site to its resolved physical strip before staging its private ports. The desktop snapshots the last confirmed owners without holding the queue lock during projection. After a release, a matching private amount projection can describe the knob even where a manual-only paste is unsupported. A pending point edit can change the retained line. Preview and delivery must still verify the actual current receipt.

## Risks and verification

Gain and fader multiplication alone commute. Exercise a parallel Send that makes incorrect ordering audible. Compare both lanes with a timed independent expectation, including the start of adoption, and verify unrelated controls and stale updates cannot take over the processor. Keep opt-in engine evidence distinct from typed projections. Restore the prior placement restriction if order cannot be established.

## UI scope

No visible change. Existing Mixer placement and history commands. Use Electron as the behavioral reference.

## Constitution and license review

Original Rust logic and tests with existing fixtures and engine. No new asset, dependency, platform authority or Node runtime.

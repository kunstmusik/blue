## Context

Windows CI has separate jobs for the portable host and desktop. The [desktop trial](../../specs/rust-development/evidence.md#phase-353-windows-launcher-verification) passed but rebuilt dependencies on repeat.

## Goals / Non-Goals

Exercise both launcher graphs without weakening tool selection or replacing any ordinary checks. Keep macOS and Linux jobs unchanged. No change to developer setup or packaging.

## Decisions

Use the existing Windows host job to fetch target dependencies under the portable lockfile. Compile blue-dev directly in rust/target under the portable pin. Run portable check and verify the launcher selected frozen Cargo for blue-data and blue-host. Keep the no-default host and simulated MIDI checks independent. In the desktop job scope the Cargo fingerprint log to the repeated command. Preserve a failing exit status and the exact named pass requirement. Include a short diagnostic for cpufeatures when available. Avoid full environment or trace dumps.

## Risks / Trade-offs

The portable job incurs another check and may need a cold registry fetch. Time it on the next push. Cargo diagnostics may change, so an absent rebuild reason is inconclusive. Never make success depend on a cache hit. Keep hosted execution separate from local workflow tests.

## UI scope

No visible change. Only CI commands and validation are affected.

## Constitution and license review

Original GPL-3.0-or-later workflow and tests. Existing Rust tools and dependencies suffice. No new Node requirement, shipped code, notices or third-party assets. Preserve feature boundaries and existing helper responsibilities.

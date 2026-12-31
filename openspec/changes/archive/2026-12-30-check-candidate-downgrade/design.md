## Context

A successful installation alone does not show whether saved data will survive a return to an earlier package.

## UI scope

No visible change. Verification runs separately from ordinary product operation.

## Goals / Non-Goals

Exercise version changes in private installation roots. Retain the original installation and data outside the test. Check journal recovery, interrupted writes, media integrity, backup and downgrade where supported.

## Decisions

Exercise the installed Linux candidate and older version in private directories, recording package identities.

Check portable journal compatibility, migration, interrupted save and render behavior at their respective test boundaries.

Record system installation and rollback gaps by platform.

## Risks / Trade-offs

Keep untested combinations explicit. An isolated result does not establish native hardware or release acceptance.

## Constitution and license review

Reviewed Principles IV–VI before and after design. Original GPL-3.0-or-later work within the existing scope. No new runtime, build or packaging dependencies or new third-party material. Keep diagnostics opt-in and generated files outside source control.

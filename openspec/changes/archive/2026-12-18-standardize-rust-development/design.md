## Context

At `8a9571755` the six most recent phase task lists all record review but none names a runnable check. The shared guides still point to Electron ownership. The desktop and portable lockfiles describe different dependency graphs.

## Goals / Non-Goals

Make work reproducible from the checkout with any assistant or a human contributor. Keep current requirements, pending acceptance and historical evidence distinct. Preserve the separate release path and independent builds.

## UI scope

No visible change. This change covers development guidance, test tooling and notice staging only.

## Decisions

- AGENTS owns the workflow, scoped guides own commands and OpenSpec owns behavior and evidence. Keep the roadmap advisory. Review the integrated result and report when independent review is unavailable.
- Check delivery fields when a change has tasks. Require completed tasks and a resolvable evidence path at archive. Exempt the exact pre-policy archives. Apply the same checklist to outstanding zoom acceptance. Automated structure checks cannot judge visual fidelity, decide license compatibility or perform review.
- Compare locked, unfiltered Cargo metadata separately per workspace. Include optional, platform and build dependencies. Reject missing declarations and changes pending human review. Inventory output goes to stdout. Compare staged notices byte for byte. Keep Electron packaging and the unsigned local Mac app separate.

## Risks / Trade-offs

Unfiltered metadata can fetch optional and cross-platform crates. Run each check in the corresponding CI job. Keep a focused offline workflow after caches are populated. Avoid a second copy of the specification or a rolling scoreboard of test counts.

## Constitution and license review

Reviewed the constitution and destination scopes before research and after design. Original GPL-3.0-or-later tooling uses existing runtimes. Preserve exact ISC and MIT notices from locked GPUI Kit assets and Tree-sitter packages as documented in the desktop provenance and release guide. No new dependencies, UI, project edits, guest execution or asset changes. Carry existing notices into the local bundle and verify their staged bytes.

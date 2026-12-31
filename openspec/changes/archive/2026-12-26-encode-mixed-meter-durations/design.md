## Context

Phase 252h. The meter-at-onset candidate in packages/blue-app/src/shared/project-editor/patch-score-time.ts at c28a6e6d4 is decoded against the project’s first meter. Electron falls back to the initial meter when the candidate loses beats. Rust previously reused the unedited duration first, producing different XML. This applies when the onset is expressed in beats as well as when it is expressed in bars.

## UI scope

No visible change. The existing Score meter command and properties views are unchanged. This concerns the saved representation of a committed edit.

## Decisions

- Keep the current accepted onset representation if it decodes to the intended span. Otherwise use a representable first-meter encoding, then retain a faithful original only when necessary. Do not convert on load or on edits to other fields.
- Use the existing timing validation and atomic history preparation. Earlier coordinates must remain untouched if a later repeat point needs a half tick. Use relative roundoff only outside repeat boundaries on standalone export. An absolute tolerance of a billionth of a beat can turn a small positive repeat into zero. Require identical resolved musical coordinates for meter changes because a nested start can define a repeating ancestor’s end. Standalone export must preserve the exact repeat point and duration for repeating objects, including those that derive their repeat from the phrase length, and all positions and spans inside them. Even a single rounding step can add a complete RepeatClassic event at the end. Reject when no faithful representation exists. Rejected edits keep redo available.
- Verify against the TypeScript data conversions and independently specified examples. Include a case where always using the first meter would be wrong. Keep the stricter Rust rejection when rounding would lose a beat fraction.

## Risks and rollback

Changing coordinates globally would rewrite historical projects. Limit encoding to explicit meter edits. Reverting the ordering leaves the XML readable in either version. The saved notation may differ after the next meter edit.

## Constitution and license review

Original Rust and test code in the existing GPL-3.0-or-later scope. The existing Electron source serves as a behavior reference. No code transfers, schema changes, dependency, desktop Node use, runtime helper, asset, native service, licensing or packaging changes.

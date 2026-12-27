## Context

At a75090f08, the shared recursive eligibility scan refuses every Machine. Electron packages/blue-data/src/live/blue-live-trigger.ts prepares notes on a detached copy, ignores placement time behavior, keeps the start offset and scales note onset and duration by 60 / Live tempo. Its private occurrence plan requires additional installed resources. Rust has a narrower managed input contract.

## UI scope

No visible change. Existing Trigger Selected, Trigger, Repeat and error reporting use the same controls. The change affects which note batches can play.

## Goals / Non-Goals

Support direct Score output with CSOUND_SCORE generation. No new editor, scripts, private voice installation, audio files, transport or grant. Reuse existing session ownership without making Clips and Live share private instrument numbers.

## Decisions

1. Check the direct object before entering the recursive scan. Reuse the Clips literal predicate and host-free processor dependency check. Keep nested objects, Audio and Both output and SCRIPT generation excluded even with an existing grant.
2. Detect literal Machines only in the requested cells. Suppress script permission requests and reject a mixed script batch before On Load, script or command dispatch in either cell order. This conservative scope matches the Clips host-free boundary. Check eligibility of all requested cells before returning script needs. A structural refusal takes priority over any missing grant, including when a script precedes a nested Machine. Other batches retain their own grants.
3. Generate on the usual detached Live path. Use the shared Live parser for quoted p-fields, requiring a positive numeric p1 before processors. Check the final target against enabled, canonical public Orchestra numbers with a nonempty body or BlueX7 definition. Match the shared scheduler and native/blue-engine/src/csound/RuntimeScoreHost.cpp resolveOwnedTarget by bounding the integer portion to 1 through 32767, allowing fractional instance suffixes. The installed managed session still checks actual availability. No private template is installed or granted as a target. Reject the entire batch on errors.
4. Keep the existing revision-bound background worker, repeat and input port. Replacing a project or powering off invalidates work. Failed preparation cannot arm Repeat. No playback action mutates an authored cell. The existing successful Repeat preference remains a history edit.

## Risks / Trade-offs

The public-number restriction and refusal of mixed scripts are narrower than Electron. Electron packages/blue-data/src/utilities/score.ts parseMachineNoteText also supports continued statements, block comments, multiline expressions and ramp expansion. Those forms remain outside the shared single-line Live parser and require separate differential coverage. Keep ordinary Score and Clips parsing unchanged. A future private or scripted path needs its own capability review. Reverting the eligibility extension restores the old refusal without a file migration.

## Constitution and license review

Reviewed before and after design. Original GPL-3.0-or-later Rust, tests and documentation within existing scopes. Blue's MIT TypeScript Machine and Live preparation serve as behavioral references under the existing rust/LICENSE-blue-data-MIT notice. Reuse the existing Blue-authored test synth. No new runtime, build or packaging dependencies, third-party assets, native services, Node integration or execution authority. No packaging or license inventory changes.

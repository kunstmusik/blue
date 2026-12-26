## Context and decisions

Phase 205a was scoped against 19808f0b5. A Machine can repeat itself or inherit repetition from a PolyObject. The current repeated flag rejects Both output with controls. Treating all occurrences as a copy of the first event risks sharing private automation or suppressing one output.

Trace rust/crates/blue-data/src/project/score/render.rs through the repeated flag and Both guard against packages/blue-data/src/sound-objects/{machine,poly-object}.ts. Record when Electron allocates voices, schedules each output, resets local automation time and applies clipping. Separate placement control identity from per-occurrence private voice identity. Bound expansion before allocation and preserve deterministic refusal outside the verified forms. Keep the ordinary single-placement path intact.

Treat the Machine’s own Repeat (timeBehavior=3) and RepeatClassic (timeBehavior=1) separately from a nonrepeating Machine under a repeating parent. The former enters the repeated guard directly. The latter also loses envelope eligibility at the parent. Resolve occurrence windows before binding private envelopes on these paths only. Keep the shared repeated and envelope guards for unqualified transforms, including simultaneous parent and child repetition. Pattern rows remain outside this slice.

## Failure and recovery

Keep generation deterministic and independent of host I/O. Fail before publishing an incomplete plan. Preserve the previous explicit refusal for unsupported combinations and restore that guard if the new path must be withdrawn. No migration is needed.

Apply Principle IV. Preserve Project Play admission on a committed snapshot and retirement of its private server. Exercise failure, cancellation, stale observations and stop/replay. Keep standalone CSD execution separate and do not broaden grants.

## UI scope

No visible change. This change concerns the compiled event schedule and private controls. Preserve the existing desktop lane display and Test actions.

## Constitution and license review

Use original Blue GPL-3.0-or-later work under LICENSING.md. Electron and live TypeScript serve as behavioral references. Preserve existing MIT and Apache-2.0 notices. No transferred source, assets, new native bindings, runtime, build or packaging dependencies, Node launches or indirect helper expansion. Existing verification tooling stays separate. No inventory or bundle changes are expected.

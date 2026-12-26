## Context and decisions

Phase 205b was scoped against 19808f0b5. Pattern rows generate a temporary source once and copy its events. The compiler currently refuses both controlled Audio and controlled Both sources. Overlapping steps need independent private envelopes and unambiguous source ownership.

Compare packages/blue-data/src/score/patterns/{pattern-layer,patterns-layer-group}.ts and packages/blue-data/src/sound-objects/machine.ts with Group::Patterns and the repeated guard in rust/crates/blue-data/src/project/score/render.rs. Derive occurrence time from the effective step length and active trigger. Pass a render-local zero source offset. Preserve group and row gates, clipping, ordering and the existing expansion budget. Avoid creating voices for padding or empty rows. The negative start disables envelope_allowed. This blocks controlled Audio in reserve_audio, while repeated blocks controlled Both. Use qualified absolute windows at each eligible trigger for both modes. Keep the shared guards for unsupported transforms.

Generation::own keys the Machine by address. The temporary row.object.clone() used for zeroing may reuse an address across rows. Carry the original row source identity into compilation separately from occurrence timing, or render from the borrowed original with a local offset override. Never key ownership by the temporary clone. Each trigger needs a distinct private voice tied to its authored row source within the compilation. Preserve rust/crates/blue-data/src/project/engine_plan.rs policy for Pattern voices. They remain compiled-only and acquire no live editor or manual update route.

## Failure and recovery

Keep generation deterministic and independent of host I/O. Fail before publishing an incomplete plan. Preserve the previous explicit refusal for unsupported combinations and restore that guard if the new path must be withdrawn. No migration is needed.

Apply Principle IV. Preserve Project Play admission on a committed snapshot and retirement of its private server. Exercise failure, cancellation, stale observations and stop/replay. Keep standalone CSD execution separate and do not broaden grants.

## UI scope

No visible change. This change concerns the compiled event schedule and private controls. Preserve the existing desktop lane display and Test actions.

## Constitution and license review

Use original Blue GPL-3.0-or-later work under LICENSING.md. Electron and live TypeScript serve as behavioral references. Preserve existing MIT and Apache-2.0 notices. No transferred source, assets, new native bindings, runtime, build or packaging dependencies, Node launches or indirect helper expansion. Existing verification tooling stays separate. No inventory or bundle changes are expected.

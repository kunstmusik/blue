## Context

Electron packages/blue-app/src/main/live-mixer-reconciliation.ts and packages/blue-app/src/main/engine-bridge.ts match effect owners and stage automation before publishing the graph. Rust has a qualified ordinary Score path for one enabled gain with a continuous linear curve. Existing manual insertion and shared launcher flows have their own qualification rules.

## Decisions

Require the original paste intent, the expected adjacent document publication and the exact projected owner. Keep live Redo tied to the exact before and after history states of the most recent qualifying paste on this pass. Defer older unproven transitions to the next Play. Rechecking an existing writer after Undo must reconcile an exact receipt, including when a switch or fader changed independently. A later edit, a gate-only projection or a reused display name cannot authorize a refused insertion. Retain only the running pass’s relevant evidence and release it at shutdown. Use the existing history, project dirty state, worker receipt and refusal mechanisms. Avoid writing manual controls to an automated parameter.

## Verification and risks

Use ordinary deterministic qualification and delivery checks plus a guarded silent capture from the desktop. Compare inserted, removed and restored output during a held voice. Separate live model and worker assertions from pointer input and physical audio evidence. Do not extend this qualification to parked, shared or scheduled runs, arbitrary control edits, concurrent rack changes or unverified automation types. If the proof fails, retain the sounding graph or retire an unresolved delivery. Revert the new desktop path to require replay without changing saved projects.

## UI scope

No visible change. Reuse existing Mixer commands, history and playback status. The intended difference is what reaches the running pass.

## Constitution and license review

Original Rust work and existing Blue-authored fixtures within the portable and desktop license scopes. No new dependency, platform interface, packaging, Node runtime behavior or additional execution authority.

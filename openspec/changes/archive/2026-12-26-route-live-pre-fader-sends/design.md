## Context

Phase 207a at 9478e224f. The routing publisher indexes post_sends and post_send_keys only. Existing gate support for both taps cannot publish a changed Pre destination.

## Decisions

Preserve the stock DSP between distinct Pre and Post spans. Replace both spans, including any static Pre writes before post_start. Measure the old and new buses after retarget and bypass to detect duplicate gain or a residual send.

In rust/crates/blue-data/src/project/csd/live_mixer/routing.rs replace Post-only enumeration for qualified sources with a deterministic traversal of both sites. Keep token ordering consistent in startup, route reconciliation, engine_plan/live.rs preview and host encoding. Verify the existing two-site wire contract in specs/132-dynamic-mixer-routing/contracts/engine.md before enabling. Preserve the prior Post-only layout for existing projects.

Use one fixed, unautomated Pre Send on a source, existing destination buses, panning off and existing Master restrictions. Compare packages/blue-app/src/main/live-mixer-parity.integration.test.ts and live-mixer-commit.ts. Preserve mute and solo gate semantics. Keep added, removed or moved owners from borrowing a token. Never fall back to an ordinary channel write for routed controls.

Keep candidate publication serialized with existing mixer revisions. Check generation and incarnation before preview, cancel and commit. On an uncertain result read back before retry. Stop retires previews and late acknowledgments. Rejection leaves project edits undoable and the audible base intact.

## Scope and rollback

Keep parameterized inserts, Pre effects, other pan modes, shared playback and additional Orchestra types as separate measured follow-ups. If qualification fails, retain the previous eligibility checks and behavior. No migration or change to authored XML is required.

## UI scope

No visible change. Existing Mixer controls, disabled states and notices remain in place. Only qualifying route publication and sound change.

## Constitution and license review

Preserve typed project edits, history and immutable playback inputs. Under Principle IV, keep Project Play on its own qualified Blue Engine server, separate from standalone CSD. Keep grants project-scoped. Use existing host adapters and keep file and engine work off the UI thread. Retain platform diagnostics wherever the managed backend is unavailable. No new OS integration.

Original GPL-3.0-or-later work within Blue under LICENSING.md. Use Electron and live TypeScript as behavioral references. Preserve MIT and Apache-2.0 notices. No copied assets or source, new runtime, build or packaging dependencies, Node launch, helper expansion or bundled files.

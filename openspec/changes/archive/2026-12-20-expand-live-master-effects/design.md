## Context

Phase 100 handles a single gain and requires a dry Master at startup. Qualify existing chains and multiple edits during playback.

## Goals / Non-Goals

Prepare eligible nonempty chains and publish ordered changes on the live worker. Prove gain, ordering, bypass, rejection and recovery with real PCM. Preserve release defaults and unrelated editors.

## UI scope

No visible change. Existing controls and panels remain unchanged. Follow the Electron live mixer reconciler and specification 130.

## Decisions

Limit the initial extension to four stereo stateless lane assignments with finite gain. Preserve the default CSD and existing gate, meter and control bindings. Require confirmation before changing the runtime base.

## Risks / Trade-offs

Delayed work must not outlive its owner. Exercise failure, replacement and cancellation with deterministic fixtures and distinguish physical or external checks.

## Constitution and license review

Original changes in the existing Rust and GPUI license scopes. No new runtime, build, Node or packaging dependencies. Compare the maintained Electron sources and retain component notices. Keep host operations outside the portable model and apply durable project edits through history.

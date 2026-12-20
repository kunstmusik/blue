## Context

Keep powered input available when Score joins an eligible project audio pass, including alongside Clips and Blue Live.

## Goals / Non-Goals

Admit eligible Score playback from parked managed input and prove participant handoff. Check keyboard and Blue Live panic, stop, stale events and replay with controlled audio. Preserve release defaults and unrelated editors.

## UI scope

No visible change. Existing controls and panels remain unchanged. Electron packages/blue-app/src/main/project-audio-coordinator.ts coordinates independent participants on a single project engine.

## Decisions

Reuse the project player and existing launch and note queues. Require document, revision and pass identity. Keep standalone input available for projects outside the scheduled profile. Preserve the existing device loss and note release boundaries.

## Risks / Trade-offs

Delayed work must not outlive its owner. Exercise failure, replacement and cancellation with deterministic fixtures and distinguish physical or external checks.

## Constitution and license review

Original changes in the existing Rust and GPUI license scopes. No new runtime, build, Node or packaging dependencies. Compare the maintained Electron sources and retain component notices. Keep host operations outside the portable model and apply durable project edits through history.

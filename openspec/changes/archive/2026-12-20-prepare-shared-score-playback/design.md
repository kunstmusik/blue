## Context

The Phase 74 shared session covers a narrow scheduled study. Broader projects need explicit compiler, transport and host qualification.

## Goals / Non-Goals

Prepare track-free Csound Score playback using the stock shared capability. Preserve authored Score statements, negotiate readiness and verify parked, playing, paused and completed states with one session owner.

## UI scope

No visible change. This slice concerns generation, transport and playback through existing controls. Compare Electron shared-project-playback.ts and specs/129-shared-score-clips-playback/contracts/engine.md at 289bdcbac. Keep the existing transport and report errors through Output.

## Decisions

Keep pure preparation separate from host resources. Use the current engine contract, stable document and run ownership, negotiated limits and explicit receipts. Choose fallback before the first publication. Use a null or file sink for audio evidence.

## Risks / Trade-offs

A stale owner, unsupported binding or missed deadline must not create a second audible performer. Verify stop and replay and keep unqualified projects on the existing path.

## Constitution and license review

Use original implementations within the existing Rust and GPUI license scopes. Use Electron as the behavior and visual reference. No copied third-party assets, dependency, notices or distribution changes. Keep canonical XML, typed document history and independent portable and desktop builds.

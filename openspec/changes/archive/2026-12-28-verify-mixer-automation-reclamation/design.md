## Context

Electron stages definitions before graph adoption in packages/blue-app/src/main/engine-bridge.ts. Rust needs a matching ordinary Score guarantee before publishing a new automated effect. The existing native test checks a direct update with a callback sink. A prepared channel may also have a cached unresolved binding.

## Decisions

Use the existing test-only switch to suspend reclamation, show an edit really is deferred, then restore production reclamation immediately before a final store batch. Change the binding generation as for processor adoption and observe the next processing block without manually draining the queue. Check a distinct value at nonzero elapsed time. Prefer this deterministic test to timing a concurrent mutation or adding audio-thread synchronization.

## Limits and verification

The test isolates the normal store and manager with a serialized publisher and one performer. It cannot establish transport delivery, concurrent compiler safety or worst-case deadlines. Revert the test independently if its fixture proves invalid.

## UI scope

No visible change. Existing processor and desktop policies stay in place.

## Constitution and license review

Original tests in the native MIT scope. No new dependencies, licenses, assets, packaging or Node usage. No new project data or execution authority.

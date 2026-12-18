## 1. Phase 8 execution

- [x] 1.1 Add private stdio to packages/blue-java. Verify framing, output isolation and shutdown with the existing Java tests and rebuild the JAR.
- [x] 1.2 Add typed Python processor requests to blue-data and the WASM replay boundary. Check malformed notes, no-host preflight, XML stability and TypeScript differential fixtures on all three targets.
- [x] 1.3 Implement opt-in Java sessions and CLI options in blue-host. Check trusted real Jython, Clojure and processor fixtures, failure paths, timeouts and cancellation with the rebuilt JAR.
- [x] 1.4 Add explicit Java playback to apps/blue-gpui. Check inert import, committed snapshots, stop, edit, undo, error and stale completion with pnpm rust:ui:test.

## 2. Delivery

- [x] 2.1 Record compatibility results, limits, license boundaries and local commands in the affected specs and project guides. Check the local build and notices.
- [x] 2.2 Run pnpm rust:verify, the offline Blue Engine check, pnpm test, pnpm lint, pnpm spec:check and git diff --check. Keep unfinished qualifications visible.

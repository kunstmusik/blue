## Context

Phase 230b. After a crash, temporary CSD files can outlive their render. Their ownership differs from a recoverable project or a user-authored CSD.

## Decisions

Use a dedicated private temporary namespace for new Rust snapshots. Keep a per-file lease and verify an exact original identity and manifest before considering a stale file. Both normal teardown and clean startup preserve active, modified, unknown and unowned files. Never sweep the general system temporary directory by filename. Restrict legacy discovery to the directory of an opened project, nonrecursive generated decimal names, an age guard and regular files. Legacy names cannot prove origin, so show location, count and exact files and ask first with Keep as the default. Record one visit per directory, serialize after project recovery and check owner again when responding. Reject changed identities, links, unexpected entries, stale prompts and competing use. Deletion is per validated file, with deleted, skipped and failed counts. Keep partial failures actionable. Use the same std filesystem, native paths, tempfile and advisory lock conventions on macOS, Linux and Windows. Preserve project recovery and ordinary sources.

Java 3ca3f405 TempFileCleaner checks once per directory with a confirmation. File.createTempFile and Electron render-command use numeric suffixes. Exclude freshly created and unsigned Rust-style leftovers. A legacy scan cannot establish a lease with Java or Electron, so explain the external-use limit.

## Electron UI reference

At ffe494e14 packages/blue-app/src/main/render-command.ts writes and normally retires decimal tempCsd files. There is no equivalent Electron startup prompt. The existing 4d01b6841 Electron shared.blue capture in openspec/changes/exercise-competing-save-recovery/design.md uses 1200×768 100% and 900×650 120%, dark macOS 2× with the transport over Score. Reuse native GPUI warning prompts with OS size, focus, icons and typography, Keep before Delete. No new custom widgets.

## Constitution and license review

Original Blue work under the existing project terms. No third-party source or assets incorporated. No new runtime, build or packaging dependencies, Node requirement, helper expansion or native service. Preserve the release default, project XML, history and execution permissions. Use Electron for visual comparison and keep authored content independent of application styles.

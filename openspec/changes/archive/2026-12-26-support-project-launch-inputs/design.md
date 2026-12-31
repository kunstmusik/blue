## Context

At 383a03518 the desktop parser accepts a single native path. Electron's packages/blue-app/src/main/main.ts opens paths through open-file-path. The separate packages/blue-cli/src/cli.ts uses disk mode by default. Neither offers Java's desktop flag pair. Java Blue 3ca3f405, blue-ui-core/src/main/java/blue/ui/core/OpenFileProcessor.java and CompileProcessor.java, supplies the references for caller-relative paths, multiple names, file URIs and whole-score generation.

## UI scope

No visible change. The command line reuses the existing project, recovery and CSD windows. Compilation runs without opening a window.

## Decisions

- Parse options and validate cardinality before loading any project. Resolve native paths in the calling process before GPUI starts. Use the existing GPUI URL parser only for absolute local file URIs. Reject remote authorities, queries, fragments, malformed escapes and encoded separators. Keep one path-specific error from suppressing unrelated positional inputs. Preserve the read-only positional project default and require a single project for editing or launch grants. Route explicitly selected backups to the existing guarded recovery prompt with no grants.
- Accept one compile input and an optional output, defaulting to the sibling .csd as in Java's fallback. Reject mixed opening and compilation. Generate a disk profile from beat zero through the end using an isolated snapshot and the existing Rust host permissions. Do not consult saved grants, start playback, save the project or modify the document's persisted range.
- Unlike Java and the TypeScript CLI, require an unused CSD destination in an existing directory. Check before running a granted compiler, then stage and flush a sibling and publish without replacement. A failed compile, failed write or late conflict leaves no partial destination. Trusted scripts are independent host actions and their own side effects cannot be rolled back.
- A sole `--blue-package-probe` exits successfully with exactly `blue-package-probe-v1` and a newline on standard output before desktop, runtime or profile initialization. The stage script checks an empty temporary profile and the AppImage workflow checks both launchers. A separate invalid-switch test exercises the usage error.
- Preserve the canonical audio root selected when parsing arguments. Reject a .blue alias resolving to a recovery copy before creating its editor. Reuse the guarded multi-open queue after startup recovery and cleanup for explicit backups, with one Welcome owner. Reject Windows drive-only URIs before URL-to-path conversion and verify an absolute result.
- Verify the output parent before opening a project or invoking authorized code. The final no-clobber publication remains authoritative in a race.

## Risks and checks

macOS, Linux and Windows share native path and tempfile APIs. Test URI boundaries, per-input errors, grant scope, both option pairs, full score, failed compilation and competing publication with disposable files. Verify native Windows drive paths and Linux startup separately. Recovery questions retain the existing window owner and stale-reply rules. Ordinary opening executes no scripts.

## Constitution and license review

Original desktop Rust within the GPL-3.0-or-later scope. References inform behavior only. Reuse the internal sine fixture, existing host compiler and GPUI URL support. No new runtime, build or packaging dependencies, Node services, platform bindings, assets or notice changes. Keep host authority explicit and XML, history and engine APIs unchanged.

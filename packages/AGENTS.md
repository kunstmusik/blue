# TypeScript and Electron maintenance

Focus on fixes, compatibility, packaging and releases. Keep the TypeScript data implementation available for differential tests. Before editing [blue-data](blue-data/AGENTS.md) or [blue-app](blue-app/AGENTS.md), read the corresponding local guidance.

## Validation

Run commands from the repository root with `pnpm`. The JavaScript and TypeScript
tooling uses the workspace-local Vite+ installation. Use `pnpm exec vp` for direct tool access.
`pnpm lint` runs the workspace lint and format checks. For formatting only, use
`pnpm format:check` or `pnpm exec vp fmt --check <paths>`.

- Start with the affected package: `pnpm --filter @blue/app test` or the relevant package test.
- Import Vitest APIs from `vite-plus/test` and browser helpers from `vite-plus/test/browser`.
- For main-process changes, run `pnpm --filter @blue/app build:main`.
- Before handoff, run `pnpm test` and `pnpm lint` when the change spans packages or shared behavior.
- Run `git diff --check` for whitespace errors.
- Keep functional workloads in ordinary CI when separating speed assertions. Use fake clocks
  and work/render counts for deterministic behavior; split oversized correctness cases into
  independent scenarios instead of moving them to performance-only execution.
- Application speed measurements use the opt-in `test:performance`, `test:performance:browser`,
  and `test:performance:engine` commands. Run acceptance on a controlled desktop/reference
  machine; hosted performance CI is manual diagnostic collection, not a PR/push/scheduled gate.
- Follow [the performance testing guide](../docs/performance-testing.md) for tags, evidence,
  measured boundaries, and `@blue/data`'s opt-in measurement command. A green
  correctness or collection job does not establish performance acceptance.

## Host boundaries

- `@blue/data` stays browser-safe and host-neutral. Keep Node built-ins, filesystem access, Electron APIs, DOM APIs and runtime processes out of its production code. Use the existing Element and Elements XML utilities.
- Electron main owns the active document, filesystem, processes, Java runtimes and Blue Engine through the versioned client. Keep renderer access on typed serializable preload and IPC contracts. Submit edits through the document bridge. Test history and runtime reconciliation.
- Use `path.join()`, `os.tmpdir()` and synthetic Windows paths in tests. Inject permission errors or use native Windows ACLs. Preserve release checks and component-specific licensing.

## Import discipline

- Use top-level static ES imports in `@blue/data` production source. Keep any host-specific or
  test-only import exceptions outside that package boundary and document them when they affect
  runtime behavior.
- Fixed application-owned asset and module sets use explicit static imports.
- `import.meta.glob` is prohibited by default. An exception requires an explicit feature
  specification for automatic discovery and deterministic validation of missing, duplicate,
  malformed, unexpected-member, and naming conditions.

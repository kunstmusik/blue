# Phase 82 — Share the user library store

## Context

Electron at e5aa3293d uses packages/blue-app/src/main/unified-library/schema.ts, repository.ts, import-export-service.ts and migration-state-store.ts. Version two recomputes selected Machine projections through @blue/data. Opening the repository can reclassify formerly unsupported items. SQL alone does not implement those changes.

## UI scope

No visible change. Phase 83 owns the panels and user actions. This change exercises the desktop host boundary before introducing those views.

## Decisions

Use a fixed Node storage entry point bundled separately from Electron. Share the repository, ordered migrations and one-time importer, including sidecar decisions, hashes, raw unsupported XML, root identities and audit records. Resolve Blue userData and the Java configuration path in the host. Use explicit isolated paths in every test. Never substitute a second database on failure. Serialize initialization of the two current hosts, retain SQLite transaction guards, and reject incompatible schemas. Keep writes user-initiated. Automatic migration is restricted to opening the library.

Use a typed versioned message boundary. Host owns worker lifetime, I/O, reply correlation, limits and shutdown. Expose no arbitrary SQL, code execution or host file operations. BlueData remains authoritative for project content. Project JavaScript stays disabled. Keep both Cargo workspaces independently buildable without packages or node_modules. Document the helper artifact and supported runtime needed for this feature.

## Risks / Trade-offs

Bundling the same storage code adds a Node runtime requirement for this feature. A parallel migration implementation would have to duplicate legacy XML classification, source audits and canonical hashes. Older clients cannot honor new coordination. Document the remaining limits before enabling recovery in Phase 86. Migration and recovery tests must never open an existing profile.

## Constitution and license review

Original Rust host glue and repository-owned TypeScript. Check all bundled dependencies, licenses and notices before staging. No third-party runtime binary is redistributed by this change.

The helper entry and Electron share `openUnifiedLibraryRepository`. A short startup transaction coordinates sidecar decisions and a separate lifetime read lease excludes destructive file replacement. The coordination stores contain no application data. SQLite releases them after a process exits. A failed startup closes its client. The Rust owner correlates requests and retires a broken connection, including on cancellation, without retrying unconfirmed writes.

The standalone builder packages the repository GPL-3.0-or-later code, MIT Blue Data with its existing Apache-2.0 BlueX7 attribution, and three existing locked parser packages. The source trees are [parse-xml 4.2.3](https://github.com/rgrove/parse-xml) and [saxes 6.0.0](https://github.com/lddubeau/saxes) under ISC and [xmlchars 2.2.0](https://github.com/lddubeau/xmlchars) under MIT. The [builder](../../../../rust/libraries/build.mjs) checks bundled versions, includes their texts and generates the inventory beside the CJS artifact. Their terms permit inclusion with the application with attribution preserved. Keep these files together in Resources/libraries. The desktop host uses existing Serde. The Node executable is supplied externally.
